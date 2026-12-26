package com.mictester;

import android.Manifest;
import android.app.Activity;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.res.ColorStateList;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.media.AudioAttributes;
import android.media.AudioDeviceCallback;
import android.media.AudioDeviceInfo;
import android.media.AudioFormat;
import android.media.AudioManager;
import android.media.AudioTrack;
import android.net.Uri;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.provider.Settings;
import android.view.Gravity;
import android.view.View;
import android.view.WindowManager;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;

public final class MainActivity extends Activity {
    private static final int SINGLE_SECONDS = 10;
    private static final int ALL_SECONDS = 5;

    private final Handler ui = new Handler(Looper.getMainLooper());
    private final Map<String, MicTest.Result> results = new HashMap<>();
    private AudioManager am;
    private List<Mic> mics = Collections.emptyList();

    private MicTest running;
    private String runningKey;
    private AudioTrack track;
    private String playingKey;
    private boolean permissionBlocked;

    private TextView status;
    private LevelView level;
    private Button mainButton;
    private LinearLayout listView;

    private final AudioDeviceCallback deviceCallback = new AudioDeviceCallback() {
        @Override public void onAudioDevicesAdded(AudioDeviceInfo[] added) { refresh(); }
        @Override public void onAudioDevicesRemoved(AudioDeviceInfo[] removed) { refresh(); }
    };

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        am = (AudioManager) getSystemService(Context.AUDIO_SERVICE);
        setVolumeControlStream(AudioManager.STREAM_MUSIC);
        buildUi();
        if (!hasPermission()) requestMic();
    }

    @Override
    protected void onStart() {
        super.onStart();
        am.registerAudioDeviceCallback(deviceCallback, ui);
        if (hasPermission()) permissionBlocked = false;
        if (running == null) showIdle();
        refresh();
    }

    @Override
    protected void onStop() {
        super.onStop();
        am.unregisterAudioDeviceCallback(deviceCallback);
        if (running != null) running.cancel();
        stopPlayback();
    }

    // ---------- дозвіл ----------

    private boolean hasPermission() {
        return checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED;
    }

    private void requestMic() {
        requestPermissions(new String[] {Manifest.permission.RECORD_AUDIO}, 1);
    }

    @Override
    public void onRequestPermissionsResult(int code, String[] permissions, int[] grants) {
        if (grants.length == 0) return; // запит перервано, це не відмова
        permissionBlocked = !hasPermission()
                && !shouldShowRequestPermissionRationale(Manifest.permission.RECORD_AUDIO);
        showIdle();
        refresh();
    }

    // ---------- тест ----------

    private void onMainButton() {
        if (running != null) {
            running.cancel();
        } else if (hasPermission()) {
            start(mics, ALL_SECONDS);
        } else if (permissionBlocked) {
            startActivity(new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                    Uri.fromParts("package", getPackageName(), null)));
        } else {
            requestMic();
        }
    }

    private void start(List<Mic> queue, int seconds) {
        if (running != null || queue.isEmpty()) return;
        stopPlayback();
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        final MicTest test = new MicTest(this);
        running = test;
        final Mic[] items = queue.toArray(new Mic[0]);
        refresh(); // одразу показуємо «Зупинити» й блокуємо решту кнопок
        new Thread(() -> {
            for (Mic mic : items) {
                ui.post(() -> {
                    runningKey = mic.key();
                    level.clear();
                    status.setText(getString(R.string.connecting, mic.title));
                    refresh();
                });
                MicTest.Result result = test.run(mic, seconds, (db, left) -> ui.post(() -> {
                    level.push(db);
                    status.setText(getString(R.string.speak, mic.title, left));
                }));
                ui.post(() -> results.put(mic.key(), result));
                if (test.isCancelled()) break;
            }
            ui.post(() -> {
                running = null;
                runningKey = null;
                getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
                level.clear();
                status.setText(R.string.done);
                refresh();
            });
        }, "mic-test").start();
    }

    // ---------- відтворення ----------

    private void play(Mic mic) {
        boolean same = mic.key().equals(playingKey);
        stopPlayback();
        if (same) return;
        MicTest.Result r = results.get(mic.key());
        try {
            track = new AudioTrack.Builder()
                    .setAudioAttributes(new AudioAttributes.Builder()
                            .setUsage(AudioAttributes.USAGE_MEDIA)
                            .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build())
                    .setAudioFormat(new AudioFormat.Builder()
                            .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                            .setSampleRate(r.sampleRate)
                            .setChannelMask(AudioFormat.CHANNEL_OUT_MONO).build())
                    .setTransferMode(AudioTrack.MODE_STATIC)
                    .setBufferSizeInBytes(r.pcm.length * 2)
                    .build();
            track.write(r.pcm, 0, r.pcm.length);
            track.play();
        } catch (IllegalStateException | IllegalArgumentException | UnsupportedOperationException e) {
            stopPlayback();
            status.setText(R.string.play_failed);
            return;
        }
        playingKey = mic.key();
        status.setText(getString(R.string.playing, mic.title));
        final AudioTrack current = track;
        ui.postDelayed(() -> {
            if (track == current) stopPlayback();
        }, r.pcm.length * 1000L / r.sampleRate + 300);
        refresh();
    }

    private void stopPlayback() {
        if (track == null) return;
        track.release();
        track = null;
        playingKey = null;
        status.setText(R.string.done);
        refresh();
    }

    // ---------- екран ----------

    private void buildUi() {
        LinearLayout root = column();
        root.setFitsSystemWindows(true);

        LinearLayout top = column();
        top.setPadding(dp(20), dp(20), dp(20), dp(16));
        TextView title = text(24, R.color.text);
        title.setText(R.string.app_name);
        title.setTypeface(Typeface.DEFAULT_BOLD);
        top.addView(title);

        status = text(16, R.color.muted);
        status.setMinLines(2);
        status.setPadding(0, dp(8), 0, dp(8));
        top.addView(status);

        level = new LevelView(this);
        top.addView(level, new LinearLayout.LayoutParams(-1, dp(72)));

        mainButton = button(true);
        mainButton.setOnClickListener(v -> onMainButton());
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
        lp.topMargin = dp(12);
        top.addView(mainButton, lp);
        root.addView(top);

        ScrollView scroll = new ScrollView(this);
        listView = column();
        listView.setPadding(dp(20), 0, dp(20), dp(20));
        scroll.addView(listView);
        root.addView(scroll, new LinearLayout.LayoutParams(-1, 0, 1));
        setContentView(root);
    }

    private void showIdle() {
        status.setText(hasPermission() ? R.string.idle
                : permissionBlocked ? R.string.permission_blocked : R.string.need_permission);
    }

    private void refresh() {
        boolean allowed = hasPermission();
        mics = Mic.list(this, am);
        mainButton.setText(running != null ? R.string.stop : allowed ? R.string.test_all
                : permissionBlocked ? R.string.open_settings : R.string.allow_mic);
        mainButton.setEnabled(!allowed || running != null || !mics.isEmpty());

        listView.removeAllViews();
        for (Mic mic : mics) listView.addView(card(mic, allowed));
        if (mics.isEmpty()) {
            TextView none = text(16, R.color.text);
            none.setText(R.string.no_mics);
            listView.addView(none);
        }
        TextView hint = text(14, R.color.muted);
        hint.setText(R.string.bt_hint);
        hint.setPadding(0, dp(8), 0, 0);
        listView.addView(hint);
    }

    private View card(Mic mic, boolean allowed) {
        LinearLayout card = column();
        card.setPadding(dp(16), dp(14), dp(16), dp(14));
        GradientDrawable bg = shape(R.color.card, 14);
        if (mic.key().equals(runningKey)) bg.setStroke(dp(2), getColor(R.color.accent));
        card.setBackground(bg);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
        lp.bottomMargin = dp(12);
        card.setLayoutParams(lp);

        TextView name = text(18, R.color.text);
        name.setText(mic.title);
        name.setTypeface(Typeface.DEFAULT_BOLD);
        card.addView(name);
        TextView kind = text(14, R.color.muted);
        kind.setText(mic.subtitle);
        card.addView(kind);

        MicTest.Result r = results.get(mic.key());
        if (r != null) {
            TextView verdict = text(16, verdictColor(r));
            verdict.setText(verdictText(r));
            verdict.setPadding(0, dp(8), 0, 0);
            card.addView(verdict);
            if (r.report != null) {
                TextView m = text(14, R.color.muted);
                m.setText(getString(R.string.metrics, Math.round(r.report.loudDb),
                        Math.round(r.report.floorDb),
                        String.format(Locale.ROOT, r.sampleRate % 1000 == 0 ? "%.0f" : "%.1f",
                                r.sampleRate / 1000.0)));
                card.addView(m);
            }
        }

        LinearLayout row = new LinearLayout(this);
        row.setPadding(0, dp(12), 0, 0);
        Button test = button(false);
        test.setText(R.string.test);
        test.setEnabled(allowed && running == null);
        test.setOnClickListener(v -> start(Collections.singletonList(mic), SINGLE_SECONDS));
        row.addView(test, new LinearLayout.LayoutParams(0, -2, 1));
        if (r != null && r.pcm != null) {
            Button play = button(false);
            play.setText(mic.key().equals(playingKey) ? R.string.playing_stop : R.string.play);
            play.setEnabled(running == null);
            play.setOnClickListener(v -> play(mic));
            LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(0, -2, 1);
            p.leftMargin = dp(10);
            row.addView(play, p);
        }
        card.addView(row);
        return card;
    }

    private String verdictText(MicTest.Result r) {
        switch (r.status) {
            case REROUTED: return getString(R.string.v_rerouted, r.actualDevice);
            case UNKNOWN_ROUTE: return getString(R.string.v_unknown_route);
            case CONNECT_FAILED: return getString(R.string.v_connect_failed);
            case OPEN_FAILED: return getString(R.string.v_open_failed);
            case CANCELLED: return getString(R.string.v_cancelled);
            default:
        }
        switch (r.report.verdict) {
            case SILENT: return getString(R.string.v_silent);
            case QUIET: return getString(R.string.v_quiet);
            case NO_SPEECH: return getString(R.string.v_no_speech);
            case CLIPPING: return getString(R.string.v_clipping);
            default: return getString(R.string.v_ok);
        }
    }

    private static int verdictColor(MicTest.Result r) {
        switch (r.status) {
            case DONE: break;
            case CANCELLED: return R.color.muted;
            case CONNECT_FAILED:
            case OPEN_FAILED: return R.color.bad;
            default: return R.color.warn;
        }
        switch (r.report.verdict) {
            case OK: return R.color.good;
            case SILENT: return R.color.bad;
            default: return R.color.warn;
        }
    }

    private LinearLayout column() {
        LinearLayout l = new LinearLayout(this);
        l.setOrientation(LinearLayout.VERTICAL);
        return l;
    }

    private TextView text(int sp, int color) {
        TextView t = new TextView(this);
        t.setTextSize(sp);
        t.setTextColor(getColor(color));
        return t;
    }

    private Button button(boolean primary) {
        Button b = new Button(this);
        b.setAllCaps(false);
        b.setTextSize(16);
        b.setMinHeight(dp(48));
        b.setGravity(Gravity.CENTER);
        b.setStateListAnimator(null);
        int color = getColor(primary ? R.color.on_accent : R.color.text);
        b.setTextColor(new ColorStateList(new int[][] {{-android.R.attr.state_enabled}, {}},
                new int[] {(color & 0xFFFFFF) | 0x66000000, color}));
        b.setBackground(new RippleDrawable(ColorStateList.valueOf(0x33FFFFFF),
                shape(primary ? R.color.accent : R.color.button, 10), null));
        return b;
    }

    private GradientDrawable shape(int color, int radius) {
        GradientDrawable d = new GradientDrawable();
        d.setColor(getColor(color));
        d.setCornerRadius(dp(radius));
        return d;
    }

    private int dp(int v) {
        return Math.round(v * getResources().getDisplayMetrics().density);
    }
}
