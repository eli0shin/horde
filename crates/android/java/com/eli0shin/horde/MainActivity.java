package com.eli0shin.horde;

import android.app.Activity;
import android.content.Intent;
import android.content.res.Configuration;
import android.os.Bundle;

public final class MainActivity extends Activity {
    private HordeView view;

    @Override
    @SuppressWarnings("deprecation")
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        getWindow().setDecorFitsSystemWindows(false);
        view = new HordeView(this);
        setContentView(view);
        view.requestFocus();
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

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        view.settings.result(request, result, data);
    }

    @Override
    protected void onDestroy() {
        view.settings.close();
        super.onDestroy();
    }
}
