using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Windows.Forms;
using Microsoft.Win32;

namespace BtMic
{
    public sealed class MainForm : Form
    {
        private const string RegistryKey = @"HKEY_CURRENT_USER\Software\BtMic";
        private const string CableUrl = "https://vb-audio.com/Cable/";
        private static readonly int[] Latencies = { 30, 60, 150 };

        private readonly ComboBox _phones = Combo();
        private readonly ComboBox _outputs = Combo();
        private readonly ComboBox _latency = Combo();
        private readonly TrackBar _gain = new TrackBar
        {
            Minimum = 0, Maximum = 400, TickFrequency = 50, SmallChange = 10, LargeChange = 50, Dock = DockStyle.Fill
        };
        private readonly Label _gainLabel = Caption("");
        private readonly ProgressBar _level = new ProgressBar { Dock = DockStyle.Fill, Height = 14 };
        private readonly Button _connect = new Button { Dock = DockStyle.Fill, Height = 44 };
        private readonly Label _status = new Label { Dock = DockStyle.Fill, AutoSize = false, Height = 44 };
        private readonly LinkLabel _hint = new LinkLabel { Dock = DockStyle.Fill, AutoSize = false, Height = 52 };
        private readonly Timer _timer = new Timer { Interval = 50 };
        private readonly TrayIcon _tray;
        private MicReceiver _receiver;
        private bool _exiting;

        public MainForm()
        {
            Text = "BtMic: мікрофон із телефону";
            Font = new Font("Segoe UI", 9.75f);
            AutoScaleMode = AutoScaleMode.Font;
            FormBorderStyle = FormBorderStyle.FixedSingle;
            MaximizeBox = false;
            StartPosition = FormStartPosition.CenterScreen;
            ClientSize = new Size(480, 440);

            var refresh = new Button { Text = "Оновити", Dock = DockStyle.Top, Height = 28 };
            refresh.Click += delegate { LoadDevices(); };

            var table = new TableLayoutPanel { Dock = DockStyle.Fill, Padding = new Padding(12), ColumnCount = 3 };
            table.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 120));
            table.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
            table.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 100));
            Row(table, Caption("Телефон"), _phones, refresh);
            Row(table, Caption("Вивід звуку"), _outputs, null);
            Row(table, Caption("Затримка"), _latency, null);
            Row(table, _gainLabel, _gain, null);
            Row(table, Caption("Рівень"), _level, null);
            Row(table, null, _connect, null);
            Row(table, null, _status, null);
            Row(table, null, _hint, null);
            Controls.Add(table);

            _latency.Items.AddRange(new object[] { "Мала", "Звичайна", "Велика (якщо звук переривається)" });
            _latency.SelectedIndex = Math.Max(0, Math.Min(2, LoadSetting("Latency", 1)));
            _gain.ValueChanged += delegate { GainChanged(); };
            _gain.Value = Math.Max(0, Math.Min(400, LoadSetting("Gain", 100)));
            GainChanged();

            _outputs.SelectedIndexChanged += delegate { UpdateHint(); };
            _hint.LinkClicked += delegate { Process.Start(new ProcessStartInfo(CableUrl) { UseShellExecute = true }); };
            _connect.Click += delegate { Toggle(); };
            _timer.Tick += delegate { _level.Value = _receiver == null ? 0 : Math.Min(100, _receiver.Level); };
            _timer.Start();
            _tray = new TrayIcon(Open, Toggle, Exit);
            try { Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath); }
            catch (Exception) { /* лишиться стандартний значок */ }

            LoadDevices();
            UpdateUi();
        }

        /// <summary>Хрестик лише ховає вікно в трей. Справжній вихід: «Вийти» в меню значка.</summary>
        protected override void OnFormClosing(FormClosingEventArgs e)
        {
            Save();
            if (e.CloseReason == CloseReason.UserClosing && !_exiting)
            {
                e.Cancel = true;
                Hide();
                if (LoadSetting("TrayHint", 0) == 0)
                {
                    Store("TrayHint", 1);
                    _tray.Notify("Програма працює далі тут, біля годинника. "
                                 + "Щоб закрити її зовсім, натисни на значок правою кнопкою і вибери «Вийти».");
                }
                return;
            }
            if (_receiver != null) _receiver.Stop();
            _tray.Dispose();
            base.OnFormClosing(e);
        }

        private void Open()
        {
            Show();
            if (WindowState == FormWindowState.Minimized) WindowState = FormWindowState.Normal;
            Activate();
        }

        /// <summary>Програму запустили ще раз: показуємо вже відкриту.</summary>
        public void OpenFromAnyThread()
        {
            try { BeginInvoke((Action)Open); }
            catch (InvalidOperationException) { /* саме закривається */ }
        }

        private void Exit()
        {
            _exiting = true;
            Close();
        }

        private void LoadDevices()
        {
            string phone = _phones.Text.Length > 0 ? _phones.Text : LoadSetting("Phone", "");
            string output = _outputs.Text.Length > 0 ? _outputs.Text : LoadSetting("Output", "");
            _phones.Items.Clear();
            _outputs.Items.Clear();
            string error = "";
            try
            {
                foreach (BluetoothDevice d in Bluetooth.PairedDevices()) _phones.Items.Add(d);
                if (_phones.Items.Count == 0)
                    error = "Немає спарених пристроїв. Увімкни Bluetooth і додай телефон у параметрах Windows.";
            }
            catch (Exception e)
            {
                error = "Bluetooth недоступний: " + e.Message;
            }
            try
            {
                foreach (string name in WaveOut.Devices()) _outputs.Items.Add(name);
            }
            catch (Exception e)
            {
                error = "Не вдалося отримати список аудіопристроїв: " + e.Message;
            }
            Select(_phones, phone, null);
            // CABLE Input важливіший за випадковий перший пристрій
            Select(_outputs, output, "CABLE Input");
            SetStatus(error.Length > 0 ? error : "Готово до підключення", error.Length > 0);
            UpdateHint();
        }

        private static void Select(ComboBox box, string saved, string preferred)
        {
            int index = box.FindStringExact(saved);
            if (saved.Length == 0 || index < 0) index = preferred == null ? -1 : box.FindString(preferred);
            if (index < 0 && box.Items.Count > 0) index = 0;
            box.SelectedIndex = index;
        }

        private void UpdateHint()
        {
            bool cable = _outputs.Text.StartsWith("CABLE", StringComparison.OrdinalIgnoreCase);
            if (cable)
            {
                _hint.Text = "У Discord, Zoom чи грі вибери мікрофон «CABLE Output».";
                _hint.LinkArea = new LinkArea(0, 0);
            }
            else
            {
                const string link = "Завантажити VB-CABLE";
                _hint.Text = "Щоб інші програми бачили телефон як мікрофон, потрібен віртуальний кабель. " + link;
                _hint.LinkArea = new LinkArea(_hint.Text.Length - link.Length, link.Length);
            }
        }

        private void Toggle()
        {
            if (_receiver != null)
            {
                _receiver.Stop();
                _receiver = null;
                SetStatus("Відключено", false);
                UpdateUi();
                return;
            }
            var phone = _phones.SelectedItem as BluetoothDevice;
            string output = _outputs.Text;
            if (phone == null || output.Length == 0)
            {
                SetStatus("Вибери телефон і пристрій для виводу звуку", true);
                Open(); // могли натиснути «Підключити» в треї
                return;
            }
            Save();
            _receiver = new MicReceiver(new BluetoothTransport(phone.Address),
                (rate, fill, failed) => new WaveOut(output, rate, fill, failed),
                Latencies[_latency.SelectedIndex]);
            _receiver.Gain = _gain.Value / 100f;
            _receiver.StateChanged += (sender, state, detail) =>
            {
                try
                {
                    BeginInvoke((Action)(() => Show(sender, state, detail)));
                }
                catch (InvalidOperationException)
                {
                    // вікно вже закрите
                }
            };
            _receiver.Start();
            UpdateUi();
        }

        private void Show(MicReceiver sender, MicState state, string detail)
        {
            if (sender != _receiver) return; // повідомлення від зупиненого з'єднання
            switch (state)
            {
                case MicState.Connecting: SetStatus("Підключення…", false, TrayIcon.Busy); break;
                case MicState.Streaming: SetStatus("Підключено, звук іде (" + detail + ")", false, TrayIcon.Active); break;
                case MicState.Waiting: SetStatus(detail + ". Пробую ще раз…", true, TrayIcon.Busy); break;
            }
        }

        private void GainChanged()
        {
            _gainLabel.Text = "Гучність " + _gain.Value + "%";
            if (_receiver != null) _receiver.Gain = _gain.Value / 100f;
        }

        private void UpdateUi()
        {
            bool idle = _receiver == null;
            _connect.Text = idle ? "Підключити" : "Відключити";
            _phones.Enabled = _outputs.Enabled = _latency.Enabled = idle;
        }

        private void SetStatus(string text, bool error) { SetStatus(text, error, TrayIcon.Idle); }

        private void SetStatus(string text, bool error, Color tray)
        {
            _tray.Update(tray, text, _receiver == null ? "Підключити" : "Відключити");
            _status.Text = text;
            _status.ForeColor = error ? Color.Firebrick : SystemColors.ControlText;
        }

        private void Save()
        {
            Store("Phone", _phones.Text);
            Store("Output", _outputs.Text);
            Store("Latency", _latency.SelectedIndex);
            Store("Gain", _gain.Value);
        }

        private static void Store(string name, object value)
        {
            try { Registry.SetValue(RegistryKey, name, value); }
            catch (Exception) { /* без збережених налаштувань програма теж працює */ }
        }

        private static T LoadSetting<T>(string name, T fallback)
        {
            try
            {
                object value = Registry.GetValue(RegistryKey, name, fallback);
                return value is T ? (T)value : fallback;
            }
            catch (Exception) { return fallback; }
        }

        private static ComboBox Combo()
        {
            return new ComboBox { DropDownStyle = ComboBoxStyle.DropDownList, Dock = DockStyle.Fill };
        }

        private static Label Caption(string text)
        {
            return new Label { Text = text, AutoSize = false, Dock = DockStyle.Fill, TextAlign = ContentAlignment.MiddleLeft };
        }

        private static void Row(TableLayoutPanel table, Control label, Control main, Control extra)
        {
            int row = table.RowCount++;
            table.RowStyles.Add(new RowStyle(SizeType.AutoSize));
            main.Margin = new Padding(3, 5, 3, 5);
            if (label != null) { label.Height = 24; table.Controls.Add(label, 0, row); }
            table.Controls.Add(main, label == null ? 0 : 1, row);
            if (extra != null) table.Controls.Add(extra, 2, row);
            else table.SetColumnSpan(main, label == null ? 3 : 2);
        }
    }
}
