package io.github.twinighted.rustifymobile;

import android.app.NativeActivity;
import android.content.Context;
import android.graphics.Color;
import android.graphics.Insets;
import android.os.Build;
import android.os.Bundle;
import android.view.View;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.widget.Toast;

/**
 * Hosts the Rustify native window.
 *
 * <p>Java is needed for three things: the system back gesture, the real window
 * insets (status bar, cutout, navigation bar, keyboard) and a way to show a
 * short message if the native side cannot start.</p>
 */
public class RustifyActivity extends NativeActivity {
    private static volatile RustifyActivity current;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        configureCutout();
        super.onCreate(savedInstanceState);
        current = this;
        if (Build.VERSION.SDK_INT >= 30) {
            Api30.setup(this);
        } else {
            // The window fits between the system bars by itself, so no padding is needed.
            onNativeInsets(0, 0, 0, 0, -1);
        }
        requestInsets();
    }

    @Override
    protected void onResume() {
        super.onResume();
        current = this;
        requestInsets();
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (hasFocus) {
            requestInsets();
        }
    }

    @Override
    protected void onDestroy() {
        if (current == this) {
            current = null;
        }
        super.onDestroy();
    }

    @Override
    public void onBackPressed() {
        onNativeBack();
    }

    private void requestInsets() {
        View decor = getWindow().getDecorView();
        decor.post(decor::requestApplyInsets);
    }

    private void configureCutout() {
        if (Build.VERSION.SDK_INT >= 28) {
            Window window = getWindow();
            WindowManager.LayoutParams lp = window.getAttributes();
            lp.layoutInDisplayCutoutMode =
                    WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
            window.setAttributes(lp);
        }
    }

    /** Shows a short message from native code, such as a startup problem. */
    public static void showMessage(final String message) {
        final RustifyActivity activity = current;
        if (activity == null) {
            return;
        }
        activity.runOnUiThread(() -> {
            if (!activity.isFinishing()) {
                Toast.makeText(activity.getApplicationContext(), message, Toast.LENGTH_LONG).show();
            }
        });
    }

    private native void onNativeBack();

    /** Insets in physical pixels from the bottom edge; {@code ime < 0} means the window fits. */
    private native void onNativeInsets(int left, int top, int right, int bottom, int ime);

    /** Only loaded on Android 11 and newer, where the decor can draw behind the system bars. */
    @android.annotation.TargetApi(30)
    private static final class Api30 {
        static void setup(final RustifyActivity activity) {
            Window window = activity.getWindow();
            window.setDecorFitsSystemWindows(false);
            window.setStatusBarColor(Color.TRANSPARENT);
            window.setNavigationBarColor(Color.TRANSPARENT);
            window.setStatusBarContrastEnforced(false);
            window.setNavigationBarContrastEnforced(false);
            WindowInsetsController controller = window.getInsetsController();
            if (controller != null) {
                controller.setSystemBarsAppearance(
                        0,
                        WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
                                | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS);
            }
            window.getDecorView().setOnApplyWindowInsetsListener((view, insets) -> {
                Insets bars = insets.getInsets(
                        WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
                Insets ime = insets.getInsets(WindowInsets.Type.ime());
                activity.onNativeInsets(
                        bars.left, bars.top, bars.right, bars.bottom, ime.bottom);
                return insets;
            });
        }
    }
}
