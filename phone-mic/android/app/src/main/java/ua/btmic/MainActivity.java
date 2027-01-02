package ua.btmic;

import android.Manifest;
import android.app.Activity;
import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothManager;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.provider.Settings;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.ArrayAdapter;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ProgressBar;
import android.widget.ScrollView;
import android.widget.Spinner;
import android.widget.Switch;
import android.widget.TextView;

import java.util.ArrayList;
import java.util.List;

public class MainActivity extends Activity {
    private static final int REQ_PERMISSIONS = 1;
    private static final int REQ_BLUETOOTH = 2;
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

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        prefs = getSharedPreferences("settings", MODE_PRIVATE);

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
                + "Екран можна вимкнути, передача триватиме.");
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
        set(status, running ? MicService.status : message);
        level.setProgress(running ? MicService.level : 0);
        set(start, running ? "Зупинити" : "Увімкнути мікрофон");
        set(mute, MicService.muted ? "Мікрофон приглушено. Увімкнути звук" : "Приглушити");
        mute.setEnabled(running);
        quality.setEnabled(!running);
        voice.setEnabled(!running);
    }

    private String message = "Вимкнено";

    @android.annotation.SuppressLint("MissingPermission") // усі дозволи перевірено на початку методу
    private void startMic() {
        message = "Вимкнено";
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
        int q = quality.getSelectedItemPosition();
        prefs.edit().putInt("quality", q).putBoolean("voice", voice.isChecked()).apply();
        MicService.muted = false;
        startForegroundService(new Intent(this, MicService.class)
                .putExtra(MicService.EXTRA_RATE, RATES[q])
                .putExtra(MicService.EXTRA_VOICE, voice.isChecked()));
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
