package io.github.twinighted.rustifymobile;

import android.app.NativeActivity;

/**
 * Hosts the Rustify native window. Only the system back gesture needs Java:
 * it is passed to the app, which closes panels and pages before it leaves.
 */
public class RustifyActivity extends NativeActivity {
    @Override
    public void onBackPressed() {
        onNativeBack();
    }

    private native void onNativeBack();
}
