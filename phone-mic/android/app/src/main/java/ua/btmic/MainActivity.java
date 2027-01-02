package ua.btmic;

import android.Manifest;
import android.app.Activity;
import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothManager;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.media.AudioAttributes;
import android.media.AudioDeviceCallback;
import android.media.AudioDeviceInfo;
import android.media.AudioFormat;
import android.media.AudioManager;
import android.media.AudioTrack;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.PowerManager;
import android.net.Uri;
import android.provider.Settings;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowManager;
import android.widget.ArrayAdapter;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ProgressBar;
import android.widget.RadioButton;
import android.widget.ScrollView;
import android.widget.Spinner;
import android.widget.Switch;
import android.widget.TextView;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

public class MainActivity extends Activity {
    private static final int REQ_PERMISSIONS = 1;
    private static final int REQ_BLUETOOTH = 2;
    private static final int REQ_TEST = 3;
    private static final int REQ_BATTERY = 4;
    private static final int TEST_SECONDS = 5;
    private static final int[] RATES = {16000, 24000, 48000};
    private static final String[] RATE_NAMES = {
            "Економна (16 кГц), найстабільніша",
            "Звичайна (24 кГц)",
            "Найкраща (48 кГц), потрібен гарний зв'язок"};

    private final Handler handler = new Handler(Looper.getMainLooper());
    private SharedPreferences prefs;
    private TextView status;
    private ProgressBar level;
    private Button start;
    private Button mute;
    private Spinner quality;
    private Switch voice;
    private LinearLayout micList;

    private final Map<String, MicTest.Result> results = new HashMap<>();
    private AudioManager am;
    private MicTest test;
    private String testKey;
    private volatile int testLevel;
    private String testText = "";
    private AudioTrack track;
    private String playingKey;
    private boolean shownRunning;

    private final AudioDeviceCallback devices = new AudioDeviceCallback() {
        @Override public void onAudioDevicesAdded(AudioDeviceInfo[] added) { showMics(); }
        @Override public void onAudioDevicesRemoved(AudioDeviceInfo[] removed) { showMics(); }
    };

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        prefs = getSharedPreferences("settings", MODE_PRIVATE);
        am = getSystemService(AudioManager.class);
        setVolumeControlStream(AudioManager.STREAM_MUSIC);
        MicService.micKey = prefs.getString("mic", "");

        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        int pad = dp(20);
        root.setPadding(pad, pad, pad, pad);

        status = new TextView(this);
        status.setTextSize(20);
        status.setGravity(Gravity.CENTER);
        add(root, status, 8);

        level = new ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal);
        level.setMax(100);
        add(root, level, 12);

        start = new Button(this);
        start.setTextSize(18);
        start.setMinHeight(dp(72));
        start.setOnClickListener(v -> {
            if (MicService.running) stopService(new Intent(this, MicService.class));
            else startMic();
            refresh();
        });
        add(root, start, 16);

        mute = new Button(this);
        mute.setOnClickListener(v -> {
            MicService.muted = !MicService.muted;
            refresh();
        });
        add(root, mute, 4);

        TextView micLabel = new TextView(this);
        micLabel.setText("Мікрофон для передачі");
        add(root, micLabel, 20);
        micList = new LinearLayout(this);
        micList.setOrientation(LinearLayout.VERTICAL);
        add(root, micList, 0);

        TextView qualityLabel = new TextView(this);
        qualityLabel.setText("Якість звуку");
        add(root, qualityLabel, 20);

        quality = new Spinner(this);
        ArrayAdapter<String> adapter =
                new ArrayAdapter<>(this, android.R.layout.simple_spinner_item, RATE_NAMES);
        adapter.setDropDownViewResource(android.R.layout.simple_spinner_dropdown_item);
        quality.setAdapter(adapter);
        quality.setSelection(Math.min(prefs.getInt("quality", 1), RATES.length - 1));
        add(root, quality, 4);

        voice = new Switch(this);
        voice.setText("Приглушувати шум і луну");
        voice.setChecked(prefs.getBoolean("voice", true));
        add(root, voice, 16);

        TextView help = new TextView(this);
        help.setText("1. Створи пару між телефоном і ПК у налаштуваннях Bluetooth.\n"
                + "2. Натисни «Увімкнути мікрофон».\n"
                + "3. На ПК відкрий BtMic, вибери цей телефон і натисни «Підключити».\n\n"
                + "Програму можна закрити, а екран вимкнути: передача триватиме, доки не натиснеш «Зупинити».");
        add(root, help, 24);

        Button pair = new Button(this);
        pair.setText("Налаштування Bluetooth");
        pair.setOnClickListener(v -> startActivity(new Intent(Settings.ACTION_BLUETOOTH_SETTINGS)));
        add(root, pair, 8);

        ScrollView scroll = new ScrollView(this);
        scroll.addView(root);
        setContentView(scroll);
    }

    @Override
    protected void onResume() {
        super.onResume();
        tick.run();
    }

    @Override
    protected void onStart() {
        super.onStart();
        am.registerAudioDeviceCallback(devices, handler);
        showMics();
    }

    @Override
    protected void onStop() {
        am.unregisterAudioDeviceCallback(devices);
        if (test != null) test.cancel();
        stopPlayback();
        super.onStop();
    }

    @Override
    protected void onPause() {
        handler.removeCallbacks(tick);
        super.onPause();
    }

    private final Runnable tick = new Runnable() {
        @Override
        public void run() {
            refresh();
            handler.postDelayed(this, 80);
        }
    };

    private void refresh() {
        boolean running = MicService.running;
        set(status, test != null ? testText : running ? MicService.status : message);
        level.setProgress(test != null ? testLevel : running ? MicService.level : 0);
        start.setEnabled(test == null);
        if (running != shownRunning) showMics(); // під час передачі тест недоступний
        set(start, running ? "Зупинити" : "Увімкнути мікрофон");
        set(mute, MicService.muted ? "Мікрофон приглушено. Увімкнути звук" : "Приглушити");
        mute.setEnabled(running);
        quality.setEnabled(!running && test == null);
        voice.setEnabled(!running && test == null);
    }

    private String message = "Вимкнено";

    @android.annotation.SuppressLint("MissingPermission") // усі дозволи перевірено на початку методу
    private void startMic() {
        message = "Вимкнено";
        stopPlayback();
        List<String> missing = new ArrayList<>();
        for (String p : required()) if (!granted(p)) missing.add(p);
        if (!missing.isEmpty()) {
            if (Build.VERSION.SDK_INT >= 33) missing.add(Manifest.permission.POST_NOTIFICATIONS);
            requestPermissions(missing.toArray(new String[0]), REQ_PERMISSIONS);
            return;
        }
        BluetoothAdapter adapter = getSystemService(BluetoothManager.class).getAdapter();
        if (adapter == null) {
            message = "У телефоні немає Bluetooth";
            return;
        }
        if (!adapter.isEnabled()) {
            startActivityForResult(new Intent(BluetoothAdapter.ACTION_REQUEST_ENABLE), REQ_BLUETOOTH);
            return;
        }
        if (askBattery()) return; // відповідь прийде в onActivityResult, і запуск продовжиться
        int q = quality.getSelectedItemPosition();
        prefs.edit().putInt("quality", q).putBoolean("voice", voice.isChecked()).apply();
        MicService.muted = false;
        startForegroundService(new Intent(this, MicService.class)
                .putExtra(MicService.EXTRA_RATE, RATES[q])
                .putExtra(MicService.EXTRA_VOICE, voice.isChecked()));
    }

    /** Один раз просить Android не присипляти програму у фоні. */
    @android.annotation.SuppressLint("BatteryLife") // передача має тривати годинами з вимкненим екраном
    private boolean askBattery() {
        if (prefs.getBoolean("batteryAsked", false)
                || getSystemService(PowerManager.class).isIgnoringBatteryOptimizations(getPackageName())) {
            return false;
        }
        prefs.edit().putBoolean("batteryAsked", true).apply();
        try {
            startActivityForResult(new Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS,
                    Uri.parse("package:" + getPackageName())), REQ_BATTERY);
            return true;
        } catch (ActivityNotFoundException e) {
            return false;
        }
    }

    private static List<String> required() {
        List<String> list = new ArrayList<>();
        list.add(Manifest.permission.RECORD_AUDIO);
        if (Build.VERSION.SDK_INT >= 31) list.add(Manifest.permission.BLUETOOTH_CONNECT);
        return list;
    }

    private boolean granted(String permission) {
        return checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED;
    }

    @Override
    public void onRequestPermissionsResult(int code, String[] permissions, int[] results) {
        if (code == REQ_TEST) {
            message = granted(Manifest.permission.RECORD_AUDIO)
                    ? "Тепер натисни «Перевірити»" : "Потрібен дозвіл на мікрофон.\nНадай його в налаштуваннях програми";
            return;
        }
        if (code != REQ_PERMISSIONS) return;
        for (String p : required()) {
            if (!granted(p)) {
                message = "Потрібен дозвіл на мікрофон і Bluetooth.\nНадай його в налаштуваннях програми";
                return;
            }
        }
        startMic();
    }

    @Override
    protected void onActivityResult(int code, int result, Intent data) {
        if (code == REQ_BLUETOOTH && result == RESULT_OK) startMic();
        if (code == REQ_BATTERY) startMic(); // працюємо і в разі відмови
    }

    // ---------- вибір і тест мікрофона ----------

    private void showMics() {
        shownRunning = MicService.running;
        micList.removeAllViews();
        String selected = MicService.micKey;
        boolean found = selected.isEmpty();
        micList.addView(card("", "Автоматично", "Мікрофон вибирає телефон", null));
        for (Mic mic : Mic.list(this, am)) {
            found |= mic.key().equals(selected);
            micList.addView(card(mic.key(), mic.title, mic.subtitle, mic));
        }
        if (!found) {
            micList.addView(card(selected, prefs.getString("micTitle", "Вибраний мікрофон"), "Не підключено", null));
        }
    }

    private View card(String key, String title, String subtitle, Mic mic) {
        boolean selected = key.equals(MicService.micKey);
        LinearLayout card = new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setPadding(dp(8), dp(8), dp(8), dp(8));
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(0xFF2B2F33);
        bg.setCornerRadius(dp(10));
        if (selected) bg.setStroke(dp(2), 0xFF64B5F6);
        card.setBackground(bg);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.topMargin = dp(8);
        card.setLayoutParams(lp);

        RadioButton radio = new RadioButton(this);
        radio.setText(title);
        radio.setTextSize(17);
        radio.setTypeface(Typeface.DEFAULT_BOLD);
        radio.setChecked(selected);
        radio.setOnClickListener(v -> {
            MicService.micKey = key;
            prefs.edit().putString("mic", key).putString("micTitle", title).apply();
            showMics();
        });
        add(card, radio, 0);
        TextView kind = new TextView(this);
        kind.setText(subtitle);
        kind.setPadding(dp(8), 0, 0, 0);
        add(card, kind, 0);

        MicTest.Result r = results.get(key);
        if (r != null) {
            TextView verdict = new TextView(this);
            verdict.setText(verdict(r));
            verdict.setTextColor(r.error == null && r.rerouted == null
                    && r.report.verdict == LevelAnalyzer.Verdict.OK ? 0xFF81C784 : 0xFFFFB74D);
            verdict.setPadding(dp(8), 0, 0, 0);
            add(card, verdict, 6);
        }

        LinearLayout row = new LinearLayout(this);
        // Для «Автоматично» тест теж працює; немає його лише у відключеного мікрофона.
        if (mic != null || key.isEmpty()) {
            boolean testing = key.equals(testKey);
            Button check = new Button(this);
            check.setText(testing ? "Зупинити" : "Перевірити");
            check.setEnabled(testing || (test == null && !MicService.running));
            check.setOnClickListener(v -> {
                if (test != null) test.cancel();
                else startTest(key, title, mic);
            });
            row.addView(check, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1));
        }
        if (r != null && r.pcm != null) {
            Button play = new Button(this);
            play.setText(key.equals(playingKey) ? "Стоп" : "Прослухати");
            play.setEnabled(test == null && !MicService.running);
            play.setOnClickListener(v -> play(key, r));
            row.addView(play, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1));
        }
        add(card, row, 4);
        return card;
    }

    private static String verdict(MicTest.Result r) {
        if (r.error != null) return r.error;
        if (r.rerouted != null) return "Телефон записав з іншого мікрофона: " + r.rerouted;
        switch (r.report.verdict) {
            case SILENT: return "Немає сигналу";
            case QUIET: return "Дуже тихо: говори ближче або перевір, чи не закритий отвір";
            case NO_SPEECH: return "Чути лише рівний шум. Повтори і говори під час тесту";
            case CLIPPING: return "Працює, але звук перевантажений. Говори тихіше або далі";
            default: return "Працює";
        }
    }

    /** Записує з тими самими якістю й шумозаглушенням, що підуть на ПК. */
    private void startTest(String key, String title, Mic mic) {
        if (!granted(Manifest.permission.RECORD_AUDIO)) {
            requestPermissions(new String[] {Manifest.permission.RECORD_AUDIO}, REQ_TEST);
            return;
        }
        stopPlayback();
        message = "Вимкнено";
        MicTest current = new MicTest();
        test = current;
        testKey = key;
        testLevel = 0;
        testText = title + ": підключаю…";
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        int rate = RATES[quality.getSelectedItemPosition()];
        boolean suppress = voice.isChecked();
        new Thread(() -> {
            MicTest.Result result = current.run(this, mic, rate, suppress, TEST_SECONDS, (peak, left) -> {
                testLevel = peak;
                handler.post(() -> testText = title + ": говори, ще " + left + " с");
            });
            handler.post(() -> {
                results.put(key, result);
                test = null;
                testKey = null;
                message = result.pcm != null ? "Готово. Натисни «Прослухати»" : "Тест не вдався";
                getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
                showMics();
            });
        }, "btmic-test").start();
        showMics();
    }

    private void play(String key, MicTest.Result r) {
        boolean same = key.equals(playingKey);
        stopPlayback();
        if (same) return;
        try {
            track = new AudioTrack.Builder()
                    .setAudioAttributes(new AudioAttributes.Builder()
                            .setUsage(AudioAttributes.USAGE_MEDIA)
                            .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build())
                    .setAudioFormat(new AudioFormat.Builder()
                            .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                            .setSampleRate(r.rate)
                            .setChannelMask(AudioFormat.CHANNEL_OUT_MONO).build())
                    .setTransferMode(AudioTrack.MODE_STATIC)
                    .setBufferSizeInBytes(r.pcm.length * 2)
                    .build();
            track.write(r.pcm, 0, r.pcm.length);
            track.play();
        } catch (IllegalStateException | IllegalArgumentException | UnsupportedOperationException e) {
            stopPlayback();
            message = "Не вдалося відтворити запис";
            return;
        }
        playingKey = key;
        AudioTrack current = track;
        handler.postDelayed(() -> {
            if (track == current) stopPlayback();
        }, r.pcm.length * 1000L / r.rate + 300);
        showMics();
    }

    private void stopPlayback() {
        if (track == null) return;
        track.release();
        track = null;
        playingKey = null;
        showMics();
    }

    private static void set(TextView view, String text) {
        if (!text.contentEquals(view.getText())) view.setText(text);
    }

    private void add(LinearLayout root, View view, int topDp) {
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.topMargin = dp(topDp);
        root.addView(view, lp);
    }

    private int dp(int v) {
        return Math.round(v * getResources().getDisplayMetrics().density);
    }
}
