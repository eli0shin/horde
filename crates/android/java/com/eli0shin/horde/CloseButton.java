package com.eli0shin.horde;

import android.content.Context;
import android.content.res.ColorStateList;
import android.graphics.Color;
import android.graphics.Insets;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.InsetDrawable;
import android.graphics.drawable.RippleDrawable;
import android.view.Gravity;
import android.view.WindowInsets;
import android.widget.FrameLayout;
import android.widget.ImageButton;

final class CloseButton extends ImageButton {
    private static final int TARGET = 48;
    private static final int MARGIN = 4;

    CloseButton(Context context, Runnable pressed) {
        super(context);
        setImageResource(R.drawable.ic_close);
        setContentDescription("Close");
        setTooltipText("Close");
        GradientDrawable circle = new GradientDrawable();
        circle.setShape(GradientDrawable.OVAL);
        circle.setColor(0x99000000);
        RippleDrawable ripple = new RippleDrawable(ColorStateList.valueOf(0x40FFFFFF), circle, null);
        setBackground(new InsetDrawable(ripple, dp(MARGIN)));
        setImageTintList(ColorStateList.valueOf(Color.WHITE));
        setScaleType(ScaleType.CENTER);
        setVisibility(GONE);
        // The keys go on to the picture.
        setFocusable(false);
        setOnClickListener(view -> pressed.run());
        setLayoutParams(new FrameLayout.LayoutParams(dp(TARGET), dp(TARGET), Gravity.TOP | Gravity.LEFT));
    }

    @Override
    public WindowInsets onApplyWindowInsets(WindowInsets insets) {
        Insets clear = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
        FrameLayout.LayoutParams place = (FrameLayout.LayoutParams) getLayoutParams();
        place.setMargins(clear.left + dp(MARGIN), clear.top + dp(MARGIN), 0, 0);
        setLayoutParams(place);
        return insets;
    }

    private int dp(int points) {
        return Math.round(points * getResources().getDisplayMetrics().density);
    }
}
