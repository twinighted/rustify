package io.github.twinighted.rustifymobile

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RadialGradient
import android.graphics.RuntimeShader
import android.graphics.Shader
import android.graphics.SweepGradient
import android.graphics.drawable.Drawable
import android.os.Build
import android.view.Choreographer
import android.view.MotionEvent
import android.view.View
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin

/**
 * The fresh-start splash animation: five green music notes and eight pink leaves orbit into
 * the centre, merge into the Spotify mark, which pops, ripples nine rings and bursts 140
 * particles over a swirling light field. It is drawn from vector shapes only and sized by
 * screen width, plays while the app loads, and ends on pure black.
 *
 * The frames come from [Choreographer] and stop when the animation ends or the view goes
 * away, so the splash uses no CPU after it is done.
 */
class SplashView(
    context: Context,
    private val shaderOn: Boolean,
    highFps: Boolean,
    private val onDone: () -> Unit,
) : View(context) {
    private val green = Color.rgb(0x1E, 0xD7, 0x60)
    private val pink = Color.rgb(0xFF, 0x7A, 0xB8)
    private val mint = Color.rgb(0x73, 0xFF, 0xB7)

    private val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
    private val stroke = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
    }
    private val radialPaint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val sweepPaint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val rayPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
    private val starPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }

    private val leafPath = Path().apply {
        moveTo(0f, 24f)
        cubicTo(22f, 0f, 68f, 0f, 90f, 24f)
        cubicTo(68f, 48f, 22f, 48f, 0f, 24f)
        close()
    }
    private val flagPath = Path()
    private val beamPath = Path()
    private val rayPath = Path()

    private val mark: Drawable? = context.getDrawable(R.drawable.ic_spotify_mark)?.mutate()

    private var radial: RadialGradient? = null
    private var sweep: SweepGradient? = null
    private var swirl: Any? = null
    private var swirlTried = false

    /** One frame every 16 ms, or every 8 ms when high performance mode asks for 120 Hz. */
    private val frameStepNanos: Long = if (highFps) FRAME_STEP_120_NANOS else FRAME_STEP_60_NANOS

    private val choreographer = Choreographer.getInstance()
    private var started = false
    private var running = false
    private var finished = false
    private var startNanos = 0L
    private var lastDrawNanos = 0L

    /** Seconds from the start of the animation, clamped to [LENGTH]. */
    private var time = 0f

    val isFinished: Boolean get() = finished

    private val frameCallback = Choreographer.FrameCallback { frameTimeNanos -> onFrame(frameTimeNanos) }

    // Deterministic star field for the times when the AGSL shader is not available (Android 12
    // and older, or a device that rejects the shader).
    private val starX: FloatArray
    private val starY: FloatArray
    private val starPhase: FloatArray
    private val starSize: FloatArray
    private val starSpeed: FloatArray

    // The 140 burst particles: direction and distance from the centre, size and start offset.
    private val particleDx = FloatArray(PARTICLE_COUNT)
    private val particleDy = FloatArray(PARTICLE_COUNT)
    private val particleSize = FloatArray(PARTICLE_COUNT)
    private val particleStart = FloatArray(PARTICLE_COUNT)

    init {
        val random = java.util.Random(7L)
        val totalStars = SMALL_STARS + BIG_STARS
        starX = FloatArray(totalStars)
        starY = FloatArray(totalStars)
        starPhase = FloatArray(totalStars)
        starSize = FloatArray(totalStars)
        starSpeed = FloatArray(totalStars)
        for (i in 0 until totalStars) {
            val big = i >= SMALL_STARS
            starX[i] = random.nextFloat()
            starY[i] = random.nextFloat()
            // Corner cells would only show half a star, so keep the centres away from the edges.
            starX[i] = 0.02f + starX[i] * 0.96f
            starY[i] = 0.02f + starY[i] * 0.96f
            starPhase[i] = random.nextFloat() * 6.2832f
            if (big) {
                starSize[i] = 2.6f + random.nextFloat() * 1.8f
                starSpeed[i] = 4f + random.nextFloat() * 3f
            } else {
                starSize[i] = 1.1f + random.nextFloat() * 1.1f
                starSpeed[i] = 7f + random.nextFloat() * 4f
            }
        }
        for (i in 0 until PARTICLE_COUNT) {
            val angle = (i.toFloat() / PARTICLE_COUNT) * 2f * PI.toFloat() + 0.2f
            val distance = 340f + (i % 4) * 62f
            particleDx[i] = cos(angle) * distance
            particleDy[i] = sin(angle) * distance
            particleSize[i] = 34f - (i % 4) * 6f
            particleStart[i] = 0.05f + (i % 6) * 0.04f
        }
        setBackgroundColor(Color.BLACK)
        // Shader pre-warm: the swirl shader is compiled here, while the system splash is still
        // on screen, so its first animated frame does not wait for the compiler. Without the GPU
        // shader splash the shader is never built and the vector backdrop is used.
        if (shaderOn && Build.VERSION.SDK_INT >= 33) {
            swirl = Agsl.create()
            swirlTried = true
        }
    }

    /** Swallows touches while the splash covers the app. */
    override fun onTouchEvent(event: MotionEvent): Boolean = true

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        if (started) begin()
    }

    override fun onDetachedFromWindow() {
        running = false
        choreographer.removeFrameCallback(frameCallback)
        swirl = null
        swirlTried = false
        mark?.callback = null
        super.onDetachedFromWindow()
    }

    /**
     * Starts the animation clock. The activity calls this once the splash window is on screen,
     * so the first frame shows the start of the orbit instead of time spent behind the system
     * splash. Calling it before the view is attached starts the animation on attach.
     */
    fun start() {
        if (started || finished) return
        started = true
        if (isAttachedToWindow) begin()
    }

    private fun begin() {
        if (running || finished) return
        running = true
        startNanos = 0L
        lastDrawNanos = 0L
        invalidate()
        choreographer.postFrameCallback(frameCallback)
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        // The fallback gradients are built around the view centre.
        radial = null
        sweep = null
    }

    /** Ends the animation at once: the activity calls this when the app goes to the background. */
    fun skip() {
        if (finished) return
        running = false
        choreographer.removeFrameCallback(frameCallback)
        time = LENGTH
        finished = true
        invalidate()
        onDone()
    }

    private fun onFrame(frameTimeNanos: Long) {
        if (!running) return
        if (startNanos == 0L) {
            startNanos = frameTimeNanos
            lastDrawNanos = frameTimeNanos - frameStepNanos
        }
        val elapsed = (frameTimeNanos - startNanos) / 1_000_000_000f
        val ended = elapsed >= LENGTH
        time = if (ended) LENGTH else elapsed
        // At most 60 frames a second, or 120 in high performance mode. The timeline stays
        // time based, so the animation ends at the same moment on every panel.
        if (ended || frameTimeNanos - lastDrawNanos >= frameStepNanos) {
            lastDrawNanos = frameTimeNanos
            invalidate()
        }
        if (ended) {
            running = false
            if (!finished) {
                finished = true
                onDone()
            }
            return
        }
        choreographer.postFrameCallback(frameCallback)
    }

    override fun onDraw(canvas: Canvas) {
        val w = width.toFloat()
        val h = height.toFloat()
        if (w <= 0f || h <= 0f) return
        canvas.drawColor(Color.BLACK)
        val t = time
        // The logo circle is LOGO_WIDTH_FRACTION of the screen width: on a narrow or wide phone
        // the whole green circle and its black waves always fit with a margin. All other sizes
        // scale with the same unit.
        val u = w * LOGO_WIDTH_FRACTION / 370f
        val cx = w * 0.5f
        val cy = h * 0.5f
        drawBackdrop(canvas, t, w, h, cx, cy, u)
        drawOrbiters(canvas, t, u, cx, cy)
        drawBurst(canvas, t, u, cx, cy)
    }

    private fun drawBackdrop(canvas: Canvas, t: Float, w: Float, h: Float, cx: Float, cy: Float, u: Float) {
        val alpha = keyed(t, BACKDROP_TIMES, BACKDROP_ALPHA)
        if (alpha <= 0f) return
        if (shaderOn && Build.VERSION.SDK_INT >= 33) {
            if (!swirlTried) {
                swirlTried = true
                swirl = Agsl.create()
            }
            val shader = swirl
            if (shader != null && Agsl.draw(shader, canvas, fill, t, w, h, alpha)) return
        }
        drawFallbackBackdrop(canvas, t, w, h, cx, cy, u, alpha)
    }

    /** Gradient and vector version of the swirl for devices without AGSL runtime shaders. */
    private fun drawFallbackBackdrop(canvas: Canvas, t: Float, w: Float, h: Float, cx: Float, cy: Float, u: Float, alpha: Float) {
        val radius = maxOf(w, h) * 0.62f
        val core = radial ?: RadialGradient(
            cx,
            cy,
            radius,
            intArrayOf(
                Color.argb(150, 0x1E, 0xD7, 0x60),
                Color.argb(120, 0x00, 0x8C, 0x9E),
                Color.argb(95, 0xFF, 0x61, 0xAD),
                Color.argb(0, 0, 0, 0),
            ),
            floatArrayOf(0f, 0.35f, 0.7f, 1f),
            Shader.TileMode.CLAMP,
        ).also { radial = it }
        radialPaint.shader = core
        radialPaint.alpha = (alpha * 255f).toInt().coerceIn(0, 255)
        canvas.drawRect(0f, 0f, w, h, radialPaint)

        canvas.save()
        canvas.rotate((t * 120f) % 360f, cx, cy)
        val spin = sweep ?: SweepGradient(
            cx,
            cy,
            intArrayOf(
                Color.argb(0, 0, 0, 0),
                Color.argb(75, 0xFF, 0x61, 0xAD),
                Color.argb(0, 0, 0, 0),
                Color.argb(85, 0x00, 0x8C, 0x9E),
                Color.argb(0, 0, 0, 0),
                Color.argb(70, 0x73, 0xFF, 0xB7),
                Color.argb(0, 0, 0, 0),
            ),
            null,
        ).also { sweep = it }
        sweepPaint.shader = spin
        sweepPaint.alpha = (alpha * 210f).toInt().coerceIn(0, 255)
        canvas.drawRect(0f, 0f, w, h, sweepPaint)
        canvas.restore()

        rayPaint.color = mint
        val reach = radius * 1.2f
        val spread = 0.022f
        val twoPi = 2f * PI.toFloat()
        for (k in 0 until RAY_COUNT) {
            val glow = 0.5f + 0.5f * sin(t * 1.8f + k * 0.9f)
            val strength = glow * glow * glow * glow
            if (strength < 0.03f) continue
            val angle = k * twoPi / RAY_COUNT + 0.25f * sin(t * 2f + k * 0.7f)
            rayPath.reset()
            rayPath.moveTo(cx, cy)
            rayPath.lineTo(cx + cos(angle - spread) * reach, cy + sin(angle - spread) * reach)
            rayPath.lineTo(cx + cos(angle + spread) * reach, cy + sin(angle + spread) * reach)
            rayPath.close()
            rayPaint.alpha = (alpha * strength * 150f).toInt().coerceIn(0, 255)
            canvas.drawPath(rayPath, rayPaint)
        }

        for (i in 0 until starX.size) {
            val twinkle = 0.5f + 0.5f * sin(t * starSpeed[i] + starPhase[i])
            val a = alpha * (0.3f + 0.7f * twinkle * twinkle)
            if (a <= 0.02f) continue
            starPaint.color = if (i >= SMALL_STARS) Color.rgb(232, 255, 245) else Color.rgb(190, 235, 215)
            starPaint.alpha = (a * 255f).toInt().coerceIn(0, 255)
            canvas.drawCircle(starX[i] * w, starY[i] * h, starSize[i] * u, starPaint)
        }
    }

    private fun drawOrbiters(canvas: Canvas, t: Float, u: Float, cx: Float, cy: Float) {
        if (t >= ORBIT_TIME) return
        val fade = keyed(t, ORBIT_TIMES, ORBIT_ALPHA)
        if (fade <= 0f) return
        val f = t / ORBIT_TIME
        val turn = f * 7f * PI.toFloat()
        val shrink = 1f - f * 0.94f
        val spin = f * 720f
        val alpha = (fade * 255f).toInt().coerceIn(0, 255)

        fill.color = green
        fill.alpha = alpha
        for (i in 0 until NOTE_COUNT) {
            val angle = NOTE_ANGLE[i] + turn
            val radius = NOTE_RADIUS[i] * ORBIT_SCALE * shrink * u
            val x = cx + cos(angle) * radius
            val y = cy + sin(angle) * radius
            val scale = NOTE_SIZE[i] * u / 100f
            canvas.save()
            canvas.translate(x, y)
            canvas.rotate(spin)
            canvas.scale(scale, scale)
            drawNote(canvas, NOTE_BEAMED[i], fill)
            canvas.restore()
        }

        fill.color = pink
        fill.alpha = alpha
        for (i in 0 until LEAF_COUNT) {
            val angle = LEAF_ANGLE[i] + LEAF_PHASE[i] * 0.1f + turn
            val radius = LEAF_RADIUS[i] * ORBIT_SCALE * shrink * u
            val x = cx + cos(angle) * radius
            val y = cy + sin(angle) * radius
            canvas.save()
            canvas.translate(x, y)
            canvas.rotate(spin)
            canvas.scale(u, u)
            canvas.translate(-45f, -24f)
            canvas.drawPath(leafPath, fill)
            canvas.restore()
        }
    }

    /** One music note in a 100-unit box centred on the origin. */
    private fun drawNote(canvas: Canvas, beamed: Boolean, paint: Paint) {
        stroke.color = paint.color
        stroke.alpha = paint.alpha
        stroke.strokeWidth = 7f
        if (!beamed) {
            canvas.save()
            canvas.translate(-14f, 32f)
            canvas.rotate(-20f)
            canvas.drawOval(-20f, -15f, 20f, 15f, paint)
            canvas.restore()
            canvas.drawLine(5f, 30f, 5f, -44f, stroke)
            flagPath.reset()
            flagPath.moveTo(5f, -44f)
            flagPath.cubicTo(12f, -30f, 30f, -28f, 32f, -6f)
            flagPath.cubicTo(27f, -22f, 16f, -24f, 5f, -19f)
            flagPath.close()
            canvas.drawPath(flagPath, paint)
        } else {
            canvas.save()
            canvas.translate(-27f, 30f)
            canvas.rotate(-20f)
            canvas.drawOval(-19f, -14f, 19f, 14f, paint)
            canvas.restore()
            canvas.save()
            canvas.translate(27f, 20f)
            canvas.rotate(-20f)
            canvas.drawOval(-19f, -14f, 19f, 14f, paint)
            canvas.restore()
            canvas.drawLine(-12f, 28f, -12f, -32f, stroke)
            canvas.drawLine(42f, 18f, 42f, -40f, stroke)
            beamPath.reset()
            beamPath.moveTo(-15.5f, -41f)
            beamPath.lineTo(45.5f, -53f)
            beamPath.lineTo(45.5f, -38f)
            beamPath.lineTo(-15.5f, -26f)
            beamPath.close()
            canvas.drawPath(beamPath, paint)
        }
    }

    /** The pop, the nine ripple rings, the 140 burst particles and the mark with its waves. */
    private fun drawBurst(canvas: Canvas, t: Float, u: Float, cx: Float, cy: Float) {
        val r = t - MERGE_AT
        if (r < 0f || r > BURST_LIFE) return

        stroke.color = green
        stroke.strokeWidth = 14f * u
        for (i in 0 until RING_COUNT) {
            val age = r - RING_START[i]
            if (age < 0f || age > RING_LIFE) continue
            val alpha = clamp01(1f - age / 1.4f)
            if (alpha <= 0f) continue
            val radius = (185f + 390f * easeOut(age / RING_LIFE)) * u
            stroke.alpha = (alpha * 255f).toInt().coerceIn(0, 255)
            canvas.drawCircle(cx, cy, radius, stroke)
        }

        fill.color = green
        for (i in 0 until PARTICLE_COUNT) {
            val age = r - particleStart[i]
            if (age < 0f || age > PARTICLE_LIFE) continue
            val alpha = if (age <= 1.0f) 1f else clamp01((1.5f - age) / 0.5f)
            if (alpha <= 0f) continue
            val travel = easeOut(clamp01(age / 1.5f))
            fill.alpha = (alpha * 255f).toInt().coerceIn(0, 255)
            canvas.drawCircle(cx + particleDx[i] * travel * u, cy + particleDy[i] * travel * u, particleSize[i] * 0.5f * u, fill)
        }

        val endFade = clamp01((BURST_LIFE - r) / END_FADE)
        val scale = springScale(r)
        if (endFade <= 0f || scale <= 0f) return
        canvas.save()
        canvas.translate(cx, cy)
        canvas.scale(scale, scale)
        val popIn = clamp01(r / 0.05f)
        val circleAlpha = popIn * endFade
        if (circleAlpha > 0f) {
            fill.color = green
            fill.alpha = (circleAlpha * 255f).toInt().coerceIn(0, 255)
            canvas.drawCircle(0f, 0f, 185f * u, fill)
        }
        val waveAlpha = clamp01((r - WAVE_DELAY) / 0.2f) * endFade
        val logo = mark
        if (waveAlpha > 0f && logo != null) {
            // The 512 x 512 mark has its disc centred at (248, 256) with radius 248: map that
            // disc onto the 370-unit green circle, so the waves keep the official ratio.
            val side = 370f * u * 512f / 496f
            val left = Math.round(-0.484375f * side)
            val top = Math.round(-0.5f * side)
            logo.setBounds(left, top, left + Math.round(side), top + Math.round(side))
            logo.alpha = (waveAlpha * 255f).toInt().coerceIn(0, 255)
            logo.draw(canvas)
        }
        canvas.restore()
    }

    /**
     * Android 13+ AGSL version of the mockup's swirl shader. It lives in its own object so
     * older Android versions never load [RuntimeShader].
     */
    @android.annotation.TargetApi(33)
    private object Agsl {
        fun create(): Any? = runCatching { RuntimeShader(SHADER) }.getOrNull()

        fun draw(shader: Any, canvas: Canvas, paint: Paint, time: Float, w: Float, h: Float, alpha: Float): Boolean {
            val agsl = shader as? RuntimeShader ?: return false
            return try {
                agsl.setFloatUniform("u_time", time)
                agsl.setFloatUniform("u_size", w, h)
                paint.shader = agsl
                paint.alpha = (alpha * 255f).toInt().coerceIn(0, 255)
                canvas.drawRect(0f, 0f, w, h, paint)
                true
            } catch (_: Throwable) {
                false
            } finally {
                paint.shader = null
                paint.alpha = 255
            }
        }

        private const val SHADER = """
uniform float u_time;
uniform float2 u_size;

float hash(float2 p) {
    float3 q = fract(float3(p.x, p.y, p.x) * 0.1031);
    q += dot(q, float3(q.y, q.z, q.x) + float3(33.33));
    return fract((q.x + q.y) * q.z);
}

half4 main(float2 coord) {
    float2 uv = coord / u_size;
    float2 p = float2((uv.x - 0.5) * 3.55 * (u_size.x / u_size.y), (uv.y - 0.5) * 3.55);
    float r = length(p);
    float a = atan(p.y, p.x);
    float t = u_time;
    float warp = a + r * 1.3 - t * 3.0 + 0.35 * sin(r * 8.0 - t * 4.0);
    float n1 = 0.5 + 0.5 * sin(warp * 4.0 + 0.8 * sin(warp * 7.0 + t));
    float n2 = 0.5 + 0.5 * sin(warp * 9.0 - t * 2.5 + r * 10.0);
    float bands = pow(n1, 2.0) * 0.75 + n2 * 0.25;
    float ca = abs(sin(warp * 5.0 + sin(r * 14.0 - t * 3.0) * 2.0));
    ca = pow(1.0 - ca, 6.0);
    float rays = pow(max(0.0, 0.5 + 0.5 * sin(a * 14.0 + 1.5 * sin(t * 2.0 + a * 3.0) + t * 1.2)), 8.0);
    float core = exp(-r * 1.7);
    float rim = exp(-pow((r - 0.66) * 4.0, 2.0));
    float energy = core * (0.15 + 0.85 * bands) + rim * 0.5 * bands + ca * core * 0.6 + rays * exp(-r * 2.4) * 0.8;
    float3 green = float3(0.075, 0.78, 0.34);
    float3 mint = float3(0.45, 1.0, 0.72);
    float3 pink = float3(1.0, 0.38, 0.68);
    float3 teal = float3(0.0, 0.55, 0.62);
    float mixp = smoothstep(0.35, 0.95, 0.5 + 0.5 * sin(warp * 2.0 - t * 2.2));
    float3 col = mix(green, pink, mixp);
    col = mix(col, teal, 0.35 * smoothstep(0.4, 0.95, 0.5 + 0.5 * sin(warp * 3.0 + t * 1.6 + 2.0)));
    col += mint * ca * 0.45;
    col += mint * rays * 0.3;
    float2 cell1 = floor(uv * float2(80.0, 140.0));
    float2 g1 = fract(uv * float2(80.0, 140.0)) - 0.5;
    float sd1 = smoothstep(0.24, 0.04, length(g1));
    float h1 = hash(cell1);
    float spark1 = step(0.968, h1) * sd1 * (0.55 + 0.45 * sin(t * 9.0 + h1 * 40.0));
    float2 cell2 = floor(uv * float2(28.0, 50.0) + 7.3);
    float2 g2 = fract(uv * float2(28.0, 50.0) + 7.3) - 0.5;
    float sd2 = smoothstep(0.1, 0.0, length(g2));
    float h2 = hash(cell2);
    float spark2 = step(0.955, h2) * sd2 * (0.5 + 0.5 * sin(t * 6.0 + h2 * 60.0));
    float alpha = clamp(energy * 0.85 + spark1 * 0.5 + spark2 * 0.8, 0.0, 1.0);
    col += float3(0.55, 0.55, 0.55) * spark1 + float3(0.9, 1.0, 0.95) * spark2;
    return half4(col * alpha, alpha);
}
"""
    }

    private companion object {
        const val MERGE_AT = 0.95f
        const val BURST_LIFE = 2.9f
        const val LENGTH = MERGE_AT + BURST_LIFE
        const val ORBIT_TIME = 1.05f
        const val RING_LIFE = 1.5f
        const val PARTICLE_LIFE = 1.6f
        const val END_FADE = 0.3f
        const val WAVE_DELAY = 0.26f
        const val FRAME_STEP_60_NANOS = 16_000_000L
        const val FRAME_STEP_120_NANOS = 8_000_000L
        const val PARTICLE_COUNT = 140
        const val RING_COUNT = 9
        const val NOTE_COUNT = 5
        const val LEAF_COUNT = 8
        const val SMALL_STARS = 90
        const val BIG_STARS = 24
        const val RAY_COUNT = 14

        /** The logo circle is this share of the screen width; the pop grows it to at most 1.2x. */
        const val LOGO_WIDTH_FRACTION = 0.30f
        /** Orbiters turn a little inside their old path so none leaves the screen. */
        const val ORBIT_SCALE = 0.85f

        val BACKDROP_TIMES = floatArrayOf(0f, 0.35f, 2.7f, 3.7f)
        val BACKDROP_ALPHA = floatArrayOf(0f, 0.9f, 0.7f, 0f)
        val ORBIT_TIMES = floatArrayOf(0f, 0.12f, 0.85f, 1.05f)
        val ORBIT_ALPHA = floatArrayOf(0f, 1f, 1f, 0f)

        val NOTE_BEAMED = booleanArrayOf(false, true, false, true, false)
        val NOTE_ANGLE = floatArrayOf(0.4f, 1.7f, 3.0f, 4.3f, 5.6f)
        val NOTE_SIZE = floatArrayOf(120f, 140f, 130f, 150f, 120f)
        val NOTE_RADIUS = floatArrayOf(500f, 560f, 470f, 600f, 520f)

        val LEAF_ANGLE = floatArrayOf(0.0f, 0.8f, 1.5f, 2.3f, 3.1f, 3.9f, 4.7f, 5.5f)
        val LEAF_PHASE = floatArrayOf(0f, 0.6f, 1.2f, 1.8f, 2.4f, 3.0f, 3.6f, 4.2f)
        val LEAF_RADIUS = floatArrayOf(430f, 540f, 470f, 610f, 440f, 570f, 500f, 620f)

        val RING_START = floatArrayOf(0.03f, 0.11f, 0.19f, 0.27f, 0.35f, 0.43f, 0.51f, 0.59f, 0.67f)

        val SPRING_TIMES = floatArrayOf(0f, 0.22f, 0.38f, 0.54f, 0.7f, 0.86f, 1.0f)
        val SPRING_SCALE = floatArrayOf(0f, 1.2f, 0.88f, 1.09f, 0.95f, 1.03f, 1.0f)

        fun clamp01(v: Float): Float = if (v < 0f) 0f else if (v > 1f) 1f else v

        fun easeOut(t: Float): Float {
            val inv = 1f - clamp01(t)
            return 1f - inv * inv * inv
        }

        fun easeInOut(t: Float): Float {
            val v = clamp01(t)
            return v * v * (3f - 2f * v)
        }

        fun keyed(t: Float, times: FloatArray, values: FloatArray): Float {
            if (t <= times[0]) return values[0]
            for (i in 1 until times.size) {
                if (t <= times[i]) {
                    val f = (t - times[i - 1]) / (times[i] - times[i - 1])
                    return values[i - 1] + (values[i] - values[i - 1]) * f
                }
            }
            return values[values.size - 1]
        }

        /** Bouncy pop: overshoots to 1.2, settles with a small shake, then rests at 1. */
        fun springScale(r: Float): Float {
            if (r <= 0f) return 0f
            if (r >= 1f) return 1f
            for (i in 1 until SPRING_TIMES.size) {
                if (r <= SPRING_TIMES[i]) {
                    val f = (r - SPRING_TIMES[i - 1]) / (SPRING_TIMES[i] - SPRING_TIMES[i - 1])
                    val eased = if (i == 1) easeOut(f) else easeInOut(f)
                    return SPRING_SCALE[i - 1] + (SPRING_SCALE[i] - SPRING_SCALE[i - 1]) * eased
                }
            }
            return 1f
        }
    }
}
