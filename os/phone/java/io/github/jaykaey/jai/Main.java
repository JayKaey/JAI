package io.github.jaykaey.jai;

import android.app.NativeActivity;
import android.os.Build;
import android.os.Bundle;
import android.window.OnBackInvokedDispatcher;

/**
 * J.A.I.'s one screen. All of him is libjai.so (Rust), which Android's NativeActivity loads; this
 * class only passes on what a native activity is never told: that Sir asked for Back (android.rs).
 */
public class Main extends NativeActivity {
    /** Android's Back (the key, the swipe from the edge): Rust closes what is on top. */
    private static native void back();

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        // (From Android 13 on Back goes to whoever asked for it; before that a native activity
        // gets it as a key, which the window toolkit keeps to itself.)
        if (Build.VERSION.SDK_INT >= 33) {
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, () -> {
                try {
                    back();
                } catch (UnsatisfiedLinkError early) {
                    // Asked before Rust was up: there is nothing to close yet.
                }
            });
        }
    }
}
