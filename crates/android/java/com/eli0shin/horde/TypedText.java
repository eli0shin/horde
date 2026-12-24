package com.eli0shin.horde;

import android.view.KeyEvent;
import android.view.inputmethod.BaseInputConnection;

final class TypedText extends BaseInputConnection {
    private final HordeView view;
    private String composing = "";

    TypedText(HordeView view) {
        super(view, false);
        this.view = view;
    }

    @Override
    public boolean commitText(CharSequence text, int cursor) {
        replaceComposing(text.toString());
        composing = "";
        return true;
    }

    @Override
    public boolean setComposingText(CharSequence text, int cursor) {
        replaceComposing(text.toString());
        composing = text.toString();
        return true;
    }

    @Override
    public boolean finishComposingText() {
        composing = "";
        return true;
    }

    // The terminal gets each character as it's typed, even from a keyboard that composes words.
    private void replaceComposing(String text) {
        int same = 0;
        while (same < Math.min(composing.length(), text.length())
            && composing.codePointAt(same) == text.codePointAt(same)) {
            same += Character.charCount(text.codePointAt(same));
        }
        int gone = composing.codePointCount(same, composing.length());
        String typed = "\b".repeat(gone) + text.substring(same);
        if (!typed.isEmpty()) {
            view.typed(typed);
        }
    }

    @Override
    public boolean deleteSurroundingText(int before, int after) {
        view.typed("\b".repeat(Math.max(before, 0)));
        return true;
    }

    @Override
    public boolean deleteSurroundingTextInCodePoints(int before, int after) {
        return deleteSurroundingText(before, after);
    }

    @Override
    public boolean performEditorAction(int action) {
        view.typed("\n");
        return true;
    }

    @Override
    public boolean sendKeyEvent(KeyEvent event) {
        return view.typedKey(event) || super.sendKeyEvent(event);
    }
}
