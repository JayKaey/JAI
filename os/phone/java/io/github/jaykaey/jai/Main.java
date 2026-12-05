package io.github.jaykaey.jai;

import android.app.NativeActivity;
import android.content.Intent;

/**
 * J.A.I.'s one screen. All of him is libjai.so (Rust), which Android's NativeActivity loads; this
 * class only keeps what a native activity is never told: that Sir called for the assistant while
 * the home screen was already there. Rust reads the counter (android.rs).
 */
public class Main extends NativeActivity {
    /** How often the assistant was called for (the corner swipe, the side key, a headset's button). */
    public static volatile int calls;

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        String action = intent.getAction();
        if (Intent.ACTION_ASSIST.equals(action) || Intent.ACTION_VOICE_COMMAND.equals(action)) {
            calls++;
        }
    }
}
