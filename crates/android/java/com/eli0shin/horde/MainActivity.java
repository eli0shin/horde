package com.eli0shin.horde;

import android.app.Activity;
import android.content.Intent;
import android.content.res.Configuration;
import android.os.Bundle;
import android.view.WindowManager;
import android.widget.FrameLayout;
import android.window.OnBackInvokedDispatcher;

public final class MainActivity extends Activity {
    private HordeView view;
    private Picker picker;
    private Networks networks;

    @Override
    @SuppressWarnings("deprecation")
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        getWindow().setDecorFitsSystemWindows(false);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        picker = new Picker(this, saved);
        view = new HordeView(this, picker);
        FrameLayout root = new FrameLayout(this);
        root.addView(view);
        root.addView(view.close);
        setContentView(root);
        view.requestFocus();
        networks = new Networks(this);
        // The on-screen keyboard takes Back at the default priority while it's up.
        getOnBackInvokedDispatcher().registerOnBackInvokedCallback(
            OnBackInvokedDispatcher.PRIORITY_OVERLAY, view::backPressed);
    }

    @Override
    protected void onStart() {
        super.onStart();
        view.back();
    }

    @Override
    protected void onStop() {
        view.leave();
        super.onStop();
    }

    @Override
    protected void onDestroy() {
        networks.stop();
        view.settings.close();
        super.onDestroy();
    }

    @Override
    protected void onSaveInstanceState(Bundle state) {
        super.onSaveInstanceState(state);
        picker.save(state);
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        picker.picked(request, result, data);
        view.settings.result(request, result, data);
    }

    @Override
    public void onConfigurationChanged(Configuration config) {
        super.onConfigurationChanged(config);
        view.configured(config);
    }

    @Override
    public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        view.windowFocused(focused);
    }
}
