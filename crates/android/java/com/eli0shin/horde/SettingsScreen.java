package com.eli0shin.horde;

import android.app.Activity;
import android.app.Dialog;
import android.content.Context;
import android.content.res.ColorStateList;
import android.content.res.TypedArray;
import android.graphics.Insets;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.os.Bundle;
import android.text.InputType;
import android.view.Gravity;
import android.view.MenuItem;
import android.view.View;
import android.view.ViewGroup.LayoutParams;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.view.inputmethod.EditorInfo;
import android.widget.Button;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.RadioButton;
import android.widget.ScrollView;
import android.widget.Switch;
import android.widget.TextView;
import android.widget.Toolbar;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.File;
import java.util.ArrayList;
import java.util.List;

final class SettingsScreen extends Dialog {
    private static final int UP = 0xFF30D158;
    private static final int CONNECTING = 0xFFFF9F0A;
    private static final int DOWN = 0xFF8E8E93;
    private static final int EDGE = 24;

    private final SettingsScreens screens;
    private final String page;
    private final List<EditText> fields = new ArrayList<>();
    private Toolbar bar;
    private LinearLayout rows;
    private String shown = "";

    SettingsScreen(Activity activity, SettingsScreens screens, String page) {
        super(activity, android.R.style.Theme_DeviceDefault_NoActionBar);
        this.screens = screens;
        this.page = page;
    }

    @Override
    @SuppressWarnings("deprecation")
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        Window window = getWindow();
        window.setDecorFitsSystemWindows(false);
        // Android ignores the main window's flag while this one covers it.
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        window.setSoftInputMode(
            WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE
                | WindowManager.LayoutParams.SOFT_INPUT_STATE_HIDDEN);

        LinearLayout root = column();
        root.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS);
        root.setOnApplyWindowInsetsListener((view, insets) -> {
            Insets clear = insets.getInsets(
                WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
            view.setPadding(clear.left, clear.top, clear.right, clear.bottom);
            return WindowInsets.CONSUMED;
        });
        bar = new Toolbar(getContext());
        bar.setNavigationIcon(drawable(android.R.attr.homeAsUpIndicator));
        bar.setNavigationContentDescription("Back");
        bar.setNavigationOnClickListener(view -> dismiss());
        root.addView(bar, new LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT));
        ScrollView scroll = new ScrollView(getContext());
        rows = column();
        rows.setPadding(0, 0, 0, dp(EDGE));
        scroll.addView(rows);
        root.addView(scroll, new LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, 0, 1));
        setContentView(root);
        refresh();
    }

    @Override
    protected void onStop() {
        super.onStop();
        screens.closed(this);
    }

    void refresh() {
        String json = SettingsScreens.nativeScreen(page);
        if (json == null || json.equals(shown) || !fields.isEmpty()) {
            return;
        }
        shown = json;
        try {
            show(new JSONObject(json));
        } catch (JSONException e) {
            throw new IllegalStateException(e);
        }
    }

    private void show(JSONObject screen) throws JSONException {
        bar.setTitle(screen.getString("title"));
        bar.getMenu().clear();
        if (!screen.isNull("save")) {
            bar.getMenu().add(screen.getString("save")).setShowAsAction(MenuItem.SHOW_AS_ACTION_ALWAYS);
            bar.setOnMenuItemClickListener(item -> {
                save();
                return true;
            });
        }
        rows.removeAllViews();
        JSONArray sections = screen.getJSONArray("sections");
        for (int i = 0; i < sections.length(); i++) {
            JSONObject section = sections.getJSONObject(i);
            if (!section.isNull("header")) {
                TextView header = text(section.getString("header"), 14, android.R.attr.colorAccent);
                header.setAccessibilityHeading(true);
                header.setPadding(dp(EDGE), dp(20), dp(EDGE), dp(4));
                rows.addView(header);
            }
            JSONArray list = section.getJSONArray("rows");
            for (int j = 0; j < list.length(); j++) {
                rows.addView(row(list.getJSONObject(j), screen));
            }
            if (!section.isNull("footer")) {
                TextView footer = text(section.getString("footer"), 13, android.R.attr.textColorSecondary);
                footer.setPadding(dp(EDGE), dp(8), dp(EDGE), dp(16));
                rows.addView(footer);
            }
        }
    }

    private View row(JSONObject row, JSONObject screen) throws JSONException {
        String title = row.getString("title");
        JSONObject kind = row.getJSONObject("kind");
        JSONObject accessory = row.getJSONObject("accessory");
        JSONObject select = row.optJSONObject("select");
        if (kind.getString("type").equals("field")) {
            return field(title, kind.getJSONObject("value"));
        }
        if (select != null && select.getString("type").equals("pick_font")) {
            return choice(title, accessory.getString("type").equals("check"), select.toString());
        }

        LinearLayout line = new LinearLayout(getContext());
        line.setGravity(Gravity.CENTER_VERTICAL);
        line.setMinimumHeight(dp(64));
        line.setPadding(dp(EDGE), dp(8), dp(12), dp(8));
        if (!row.isNull("dot")) {
            LinearLayout.LayoutParams size = new LinearLayout.LayoutParams(dp(10), dp(10));
            size.setMarginEnd(dp(16));
            line.addView(dot(row.getString("dot")), size);
        }
        LinearLayout words = column();
        int color = row.getBoolean("destructive") ? android.R.attr.colorError
            : row.getBoolean("action") ? android.R.attr.colorAccent
            : android.R.attr.textColorPrimary;
        words.addView(text(title, 18, color));
        String detail = kind.optString("value");
        if (!detail.isEmpty()) {
            words.addView(text(detail, 14, android.R.attr.textColorSecondary));
        }
        line.addView(words, new LinearLayout.LayoutParams(0, LayoutParams.WRAP_CONTENT, 1));
        if (accessory.getString("type").equals("stepper")) {
            double size = accessory.getJSONObject("value").getDouble("value");
            double step = screen.getDouble("size_step");
            line.addView(button("\u2212", "Smaller", size > screen.getDouble("size_min"), () -> size(size - step)));
            line.addView(button("+", "Larger", size < screen.getDouble("size_max"), () -> size(size + step)));
        }
        if (accessory.getString("type").equals("switch")) {
            Switch toggle = new Switch(getContext());
            toggle.setChecked(accessory.getJSONObject("value").getBoolean("on"));
            toggle.setClickable(false);
            toggle.setFocusable(false);
            line.addView(toggle);
        }
        if (!row.isNull("info")) {
            String info = row.getJSONObject("info").toString();
            line.addView(button("Edit", "Edit " + title, true, () -> act(info)));
        }
        if (select != null) {
            String act = select.toString();
            line.setBackground(drawable(android.R.attr.selectableItemBackground));
            line.setOnClickListener(view -> act(act));
        }
        return line;
    }

    private View choice(String title, boolean chosen, String act) {
        RadioButton choice = new RadioButton(getContext());
        choice.setText(title);
        choice.setTextSize(18);
        choice.setChecked(chosen);
        choice.setMinimumHeight(dp(56));
        choice.setPadding(dp(16), 0, dp(EDGE), 0);
        choice.setOnClickListener(view -> act(act));
        LinearLayout.LayoutParams fill =
            new LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT);
        fill.setMarginStart(dp(16));
        choice.setLayoutParams(fill);
        return choice;
    }

    private View field(String title, JSONObject value) throws JSONException {
        TextView label = text(title, 14, android.R.attr.textColorSecondary);
        EditText field = new EditText(getContext());
        field.setId(View.generateViewId());
        field.setSingleLine(true);
        field.setInputType(switch (title) {
            case "Port" -> InputType.TYPE_CLASS_NUMBER;
            case "Host" -> InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI;
            default -> InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS;
        });
        field.setImeOptions(title.equals("Port") ? EditorInfo.IME_ACTION_DONE : EditorInfo.IME_ACTION_NEXT);
        field.setHint(value.getString("placeholder"));
        field.setText(value.getString("text"));
        label.setLabelFor(field.getId());
        fields.add(field);
        LinearLayout both = column();
        both.setPadding(dp(EDGE), dp(12), dp(EDGE), 0);
        both.addView(label);
        both.addView(field);
        return both;
    }

    private void act(String act) {
        String json = screens.onTop(this) ? SettingsScreens.nativeAct(act) : null;
        if (json == null) {
            return;
        }
        try {
            JSONObject next = new JSONObject(json);
            if (!next.isNull("open")) {
                screens.push(next.getJSONObject("open"));
            }
            if (next.getBoolean("pick_fonts")) {
                screens.pickFonts();
            }
            if (!next.isNull("share")) {
                screens.share(new File(next.getString("share")));
            }
            if (!next.isNull("refused")) {
                screens.alert("Can't share the log", next.getString("refused"));
            }
            if (next.getBoolean("close")) {
                dismiss();
            }
        } catch (JSONException e) {
            throw new IllegalStateException(e);
        }
        screens.refresh();
    }

    private void size(double size) {
        SettingsScreens.nativeFontSize(size);
        screens.refresh();
    }

    private void save() {
        JSONArray typed = new JSONArray();
        for (EditText field : fields) {
            typed.put(field.getText().toString());
        }
        String refused = SettingsScreens.nativeSave(page, typed.toString());
        if (refused != null) {
            screens.alert("Can't save the machine", refused);
            return;
        }
        dismiss();
        screens.refresh();
    }

    private Button button(String label, String description, boolean enabled, Runnable pressed) {
        Button button = new Button(getContext(), null, android.R.attr.borderlessButtonStyle);
        button.setText(label);
        button.setAllCaps(false);
        button.setTextSize(label.length() == 1 ? 24 : 16);
        button.setMinimumWidth(dp(56));
        button.setMinWidth(dp(56));
        button.setContentDescription(description);
        button.setEnabled(enabled);
        button.setOnClickListener(view -> pressed.run());
        return button;
    }

    private View dot(String state) {
        int color = switch (state) {
            case "up" -> UP;
            case "connecting" -> CONNECTING;
            default -> DOWN;
        };
        GradientDrawable circle = new GradientDrawable();
        circle.setShape(GradientDrawable.OVAL);
        circle.setColor(color);
        View dot = new View(getContext());
        dot.setBackground(circle);
        return dot;
    }

    private LinearLayout column() {
        LinearLayout column = new LinearLayout(getContext());
        column.setOrientation(LinearLayout.VERTICAL);
        return column;
    }

    private TextView text(String text, int size, int color) {
        TextView view = new TextView(getContext());
        view.setText(text);
        view.setTextSize(size);
        try (TypedArray found = getContext().obtainStyledAttributes(new int[] {color})) {
            ColorStateList colors = found.getColorStateList(0);
            if (colors != null) {
                view.setTextColor(colors);
            }
        }
        return view;
    }

    private Drawable drawable(int attribute) {
        try (TypedArray found = getContext().obtainStyledAttributes(new int[] {attribute})) {
            return found.getDrawable(0);
        }
    }

    private int dp(int points) {
        return Math.round(points * getContext().getResources().getDisplayMetrics().density);
    }
}
