package com.eli0shin.horde;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Intent;
import android.content.res.Configuration;
import android.graphics.Insets;
import android.graphics.Rect;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.os.Process;
import android.os.SystemClock;
import android.provider.Settings;
import android.text.InputType;
import android.view.Choreographer;
import android.view.ContextMenu;
import android.view.GestureDetector;
import android.view.KeyCharacterMap;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.RoundedCorner;
import android.view.Surface;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.ViewConfiguration;
import android.view.WindowInsets;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;

import java.io.File;
import java.util.ArrayList;
import java.util.List;

final class HordeView extends SurfaceView implements SurfaceHolder.Callback, Choreographer.FrameCallback {
    static {
        System.loadLibrary("horde_android");
    }

    private static final int STARTED = 0;
    private static final int MOVED = 1;
    private static final int ENDED = 2;
    private static final int CANCELLED = 3;

    private final Handler main = new Handler(Looper.getMainLooper());
    private final Runnable wake = this::nativeWake;
    private final Runnable timer = this::nativeWake;
    private final Activity activity;
    private final Picker picker;
    final CloseButton close;
    private boolean frameScheduled;
    private boolean keyboardShown;
    final SettingsScreens settings;
    private final GestureDetector swipes;
    private int unmoved;

    HordeView(Activity context, Picker picker) {
        super(context);
        activity = context;
        this.picker = picker;
        close = new CloseButton(context, this::nativeClosePressed);
        settings = new SettingsScreens(context);
        setFocusable(true);
        setFocusableInTouchMode(true);
        getHolder().addCallback(this);
        swipes = new GestureDetector(context, new Swipes());
        // A flick right after a tap would be a double tap's second half, which reports no fling.
        swipes.setOnDoubleTapListener(null);
        swipes.setIsLongpressEnabled(false);
        String name = Settings.Global.getString(context.getContentResolver(), Settings.Global.DEVICE_NAME);
        long sinceLaunch = SystemClock.elapsedRealtime() - Process.getStartElapsedRealtime();
        nativeCreate(
            new File(context.getFilesDir(), "horde").getPath(),
            name == null ? android.os.Build.MODEL : name,
            "Android " + android.os.Build.VERSION.RELEASE,
            sinceLaunch);
        configured(getResources().getConfiguration());
    }

    void configured(Configuration config) {
        boolean dark = (config.uiMode & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES;
        boolean keyboard = config.keyboard != Configuration.KEYBOARD_NOKEYS
            && config.hardKeyboardHidden == Configuration.HARDKEYBOARDHIDDEN_NO;
        nativeConfiguration(dark, keyboard, ViewConfiguration.getLongPressTimeout());
    }

    void backPressed() {
        nativeBackPressed();
    }

    void showCloseButton(boolean shown) {
        close.setVisibility(shown ? VISIBLE : GONE);
    }

    void windowFocused(boolean focused) {
        nativeFocus(focused);
    }

    void leave() {
        if (!activity.isChangingConfigurations()) {
            nativeLeave(SystemClock.elapsedRealtime());
        }
    }

    void back() {
        nativeBack(SystemClock.elapsedRealtime());
    }

    static void letGo() {
        nativeLetGo();
    }

    static void network(boolean usable, long network, long beneath) {
        nativeNetwork(usable, network, beneath);
    }

    static void picked(String terminal, String[] uris) {
        nativePicked(terminal, uris);
    }

    static void failed(String title, String body) {
        nativeFailed(title, body);
    }

    void keepConnection(long ms) {
        KeepConnection.start(getContext(), ms);
    }

    void stopKeeping() {
        KeepConnection.stop(getContext());
    }

    boolean openLink(String url) {
        Intent open = new Intent(Intent.ACTION_VIEW)
            .setData(Uri.parse(url).normalizeScheme())
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        try {
            getContext().startActivity(open);
            return true;
        } catch (ActivityNotFoundException | SecurityException e) {
            return false;
        }
    }

    void share(String terminal, float x, float y) {
        picker.pickFor(terminal);
        showContextMenu(x, y);
    }

    @Override
    protected void onCreateContextMenu(ContextMenu menu) {
        picker.fill(menu);
    }

    Attachments attachments() {
        return new Attachments(getContext().getApplicationContext().getContentResolver());
    }

    private float density() {
        return getResources().getDisplayMetrics().density;
    }

    // Android never stops an activity that Home covers before it has resumed, but it still hides the window.
    @Override
    protected void onWindowVisibilityChanged(int visibility) {
        super.onWindowVisibilityChanged(visibility);
        if (visibility == VISIBLE) {
            back();
        } else {
            leave();
        }
    }

    @Override
    public void surfaceCreated(SurfaceHolder holder) {
        boolean dark = (getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK)
            == Configuration.UI_MODE_NIGHT_YES;
        nativeSurfaceCreated(
            holder.getSurface(),
            holder.getSurfaceFrame().width(),
            holder.getSurfaceFrame().height(),
            density(),
            dark);
    }

    @Override
    public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
        nativeSurfaceChanged(width, height, density());
    }

    @Override
    public void surfaceDestroyed(SurfaceHolder holder) {
        nativeSurfaceDestroyed();
    }

    @Override
    public WindowInsets onApplyWindowInsets(WindowInsets insets) {
        Insets bars = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
        Insets keyboard = insets.getInsets(WindowInsets.Type.ime());
        configured(getResources().getConfiguration());
        nativeInsets(
            new int[] {bars.top, bars.right, bars.bottom, bars.left},
            new int[] {
                radius(insets, RoundedCorner.POSITION_TOP_LEFT),
                radius(insets, RoundedCorner.POSITION_TOP_RIGHT),
                radius(insets, RoundedCorner.POSITION_BOTTOM_RIGHT),
                radius(insets, RoundedCorner.POSITION_BOTTOM_LEFT),
            },
            keyboard.bottom,
            density());
        return WindowInsets.CONSUMED;
    }

    private static int radius(WindowInsets insets, int position) {
        RoundedCorner corner = insets.getRoundedCorner(position);
        return corner == null ? 0 : corner.getRadius();
    }

    @Override
    public void doFrame(long nanos) {
        frameScheduled = false;
        nativeFrame();
    }

    void scheduleFrame() {
        if (!frameScheduled) {
            frameScheduled = true;
            Choreographer.getInstance().postFrameCallback(this);
        }
    }

    void wakeAfter(long ms) {
        main.removeCallbacks(timer);
        main.postDelayed(timer, ms);
    }

    void postWake() {
        main.post(wake);
    }

    void showKeyboard(boolean shown) {
        keyboardShown = shown;
        InputMethodManager keyboards = getContext().getSystemService(InputMethodManager.class);
        if (shown) {
            requestFocus();
            keyboards.restartInput(this);
            keyboards.showSoftInput(this, 0);
        } else {
            keyboards.hideSoftInputFromWindow(getWindowToken(), 0);
        }
    }

    void copy(String text) {
        getContext().getSystemService(ClipboardManager.class).setPrimaryClip(ClipData.newPlainText("Horde", text));
    }

    void openSettings(String pages) {
        settings.open(pages);
    }

    void settingsChanged() {
        settings.refresh();
    }

    void pickFonts() {
        settings.pickFonts();
    }

    private ClipData clipboard() {
        return getContext().getSystemService(ClipboardManager.class).getPrimaryClip();
    }

    String clipboardText() {
        ClipData clip = clipboard();
        if (clip == null || clip.getItemCount() == 0) {
            return "";
        }
        ClipData.Item item = clip.getItemAt(0);
        if (item.getText() != null) {
            return item.getText().toString();
        }
        // A copied web address can come as a URI alone.
        Uri uri = item.getUri();
        return uri == null || Picker.isFile(uri) ? "" : uri.toString();
    }

    String[] clipboardFiles() {
        ClipData clip = clipboard();
        return clip == null ? new String[0] : Picker.uris(clip);
    }

    // Back's edge swipe leaves these alone, so a selection's handle there still drags.
    void keepFromBack(int[] edges) {
        List<Rect> rects = new ArrayList<>();
        for (int i = 0; i + 3 < edges.length; i += 4) {
            rects.add(new Rect(edges[i], edges[i + 1], edges[i + 2], edges[i + 3]));
        }
        setSystemGestureExclusionRects(rects);
    }

    @Override
    public boolean onCheckIsTextEditor() {
        return keyboardShown;
    }

    @Override
    public InputConnection onCreateInputConnection(EditorInfo info) {
        if (!keyboardShown) {
            return null;
        }
        info.inputType = InputType.TYPE_CLASS_TEXT
            | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS;
        info.imeOptions = EditorInfo.IME_FLAG_NO_EXTRACT_UI
            | EditorInfo.IME_FLAG_NO_FULLSCREEN
            | EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
            | EditorInfo.IME_ACTION_NONE;
        return new TypedText(this);
    }

    void typed(String text) {
        nativeText(text);
    }

    boolean typedKey(KeyEvent event) {
        return key(event, true);
    }

    private boolean key(KeyEvent event) {
        boolean typed = event.getDeviceId() == KeyCharacterMap.VIRTUAL_KEYBOARD
            || (event.getFlags() & KeyEvent.FLAG_SOFT_KEYBOARD) != 0;
        return key(event, typed);
    }

    private boolean key(KeyEvent event, boolean onScreen) {
        int meta = event.getMetaState();
        int typing = meta & ~(KeyEvent.META_CTRL_MASK | KeyEvent.META_META_MASK);
        return nativeKey(
            event.getKeyCode(),
            meta,
            event.getUnicodeChar(typing),
            event.getUnicodeChar(0),
            event.getAction() == KeyEvent.ACTION_DOWN,
            event.getRepeatCount() > 0,
            onScreen);
    }

    @Override
    public boolean onKeyDown(int code, KeyEvent event) {
        return key(event) || super.onKeyDown(code, event);
    }

    @Override
    public boolean onKeyUp(int code, KeyEvent event) {
        return key(event) || super.onKeyUp(code, event);
    }

    @Override
    public boolean onTouchEvent(MotionEvent event) {
        swipes.onTouchEvent(event);
        long time = event.getEventTime();
        int index = event.getActionIndex();
        switch (event.getActionMasked()) {
            case MotionEvent.ACTION_DOWN:
            case MotionEvent.ACTION_POINTER_DOWN:
                unmoved |= 1 << event.getPointerId(index);
                touch(STARTED, event, index, time);
                return true;
            case MotionEvent.ACTION_MOVE:
                unmoved = 0;
                for (int past = 0; past < event.getHistorySize(); past++) {
                    for (int i = 0; i < event.getPointerCount(); i++) {
                        nativeTouch(
                            MOVED,
                            event.getPointerId(i),
                            event.getHistoricalX(i, past) / density(),
                            event.getHistoricalY(i, past) / density(),
                            event.getHistoricalEventTime(past),
                            i == event.getPointerCount() - 1);
                    }
                }
                for (int i = 0; i < event.getPointerCount(); i++) {
                    touch(MOVED, event, i, time);
                }
                return true;
            case MotionEvent.ACTION_POINTER_UP:
            case MotionEvent.ACTION_UP:
                boolean cancelled = (event.getFlags() & MotionEvent.FLAG_CANCELED) != 0;
                int lifted = 1 << event.getPointerId(index);
                // Android can report a whole swipe as a touch and a lift. After any other, a move at the lift
                // would read as the finger stopping, and Rune's lists wouldn't coast.
                if (!cancelled && (unmoved & lifted) != 0) {
                    touch(MOVED, event, index, time);
                }
                unmoved &= ~lifted;
                touch(cancelled ? CANCELLED : ENDED, event, index, time);
                return true;
            case MotionEvent.ACTION_CANCEL:
                unmoved = 0;
                for (int i = 0; i < event.getPointerCount(); i++) {
                    touch(CANCELLED, event, i, time);
                }
                return true;
            default:
                return super.onTouchEvent(event);
        }
    }

    private void touch(int phase, MotionEvent event, int index, long time) {
        float density = density();
        nativeTouch(
            phase,
            event.getPointerId(index),
            event.getX(index) / density,
            event.getY(index) / density,
            time,
            index == event.getPointerCount() - 1);
    }

    private final class Swipes extends GestureDetector.SimpleOnGestureListener {
        @Override
        public boolean onFling(MotionEvent from, MotionEvent to, float velocityX, float velocityY) {
            nativeFlung(velocityY / density());
            if (from == null) {
                return false;
            }
            float left = from.getX() - to.getX();
            float across = Math.abs(from.getY() - to.getY());
            if (left > 2 * across && -velocityX > 2 * Math.abs(velocityY)) {
                nativeSwipedLeft(from.getX() / density(), left / density());
            }
            return false;
        }
    }

    private native void nativeCreate(String folder, String deviceName, String system, long sinceLaunchMs);
    private native void nativeSurfaceCreated(Surface surface, int width, int height, float density, boolean dark);
    private native void nativeSurfaceChanged(int width, int height, float density);
    private native void nativeSurfaceDestroyed();
    private native void nativeFrame();
    private native void nativeWake();
    private native void nativeInsets(int[] bars, int[] corners, int keyboard, float density);
    private native void nativeConfiguration(boolean dark, boolean hardwareKeyboard, int longPressMs);
    private native void nativeBackPressed();
    private native void nativeClosePressed();
    private native void nativeFocus(boolean focused);
    private native void nativeTouch(int phase, int pointer, float x, float y, long timeMs, boolean sampleEnds);
    private native void nativeFlung(float velocity);
    private native void nativeSwipedLeft(float from, float by);
    private native boolean nativeKey(
        int keyCode, int meta, int typed, int unmodified, boolean down, boolean repeat, boolean onScreen);
    private native void nativeText(String text);
    private native void nativeLeave(long now);
    private native void nativeBack(long now);
    private static native void nativeLetGo();
    private static native void nativeNetwork(boolean usable, long network, long beneath);
    private static native void nativePicked(String terminal, String[] uris);
    private static native void nativeFailed(String title, String body);
}
