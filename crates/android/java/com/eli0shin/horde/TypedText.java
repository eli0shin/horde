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
        composing = "";
        view.typed(text.toString());
        return true;
    }

    @Override
    public boolean setComposingText(CharSequence text, int cursor) {
        composing = text.toString();
        return true;
    }

    @Override
    public boolean finishComposingText() {
        String text = composing;
        composing = "";
        if (!text.isEmpty()) {
            view.typed(text);
        }
        return true;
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
        return view.key(event) || super.sendKeyEvent(event);
    }
}
