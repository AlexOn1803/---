package com.mictester;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.view.View;

import java.util.Arrays;

/** Стрічка гучності: новий звук зʼявляється праворуч. */
final class LevelView extends View {
    private static final int BARS = 60;
    private final float[] values = new float[BARS];
    private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
    private int next;

    LevelView(Context c) {
        super(c);
        paint.setStrokeCap(Paint.Cap.ROUND);
        setContentDescription(c.getString(R.string.level_label));
    }

    void push(double db) {
        values[next] = (float) Math.max(0, Math.min(1, (db + 70) / 65)); // −70…−5 дБ
        next = (next + 1) % BARS;
        invalidate();
    }

    void clear() {
        Arrays.fill(values, 0);
        next = 0;
        invalidate();
    }

    @Override
    protected void onDraw(Canvas canvas) {
        float step = getWidth() / (float) BARS;
        float mid = getHeight() / 2f;
        paint.setStrokeWidth(step * 0.55f);
        for (int i = 0; i < BARS; i++) {
            float v = values[(next + i) % BARS];
            paint.setColor(getContext().getColor(
                    v == 0 ? R.color.button : v > 0.95f ? R.color.bad : R.color.accent));
            float half = Math.max(1, v * (mid - step));
            float x = step * (i + 0.5f);
            canvas.drawLine(x, mid - half, x, mid + half, paint);
        }
    }
}
