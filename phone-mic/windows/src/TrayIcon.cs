using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Windows.Forms;

namespace BtMic
{
    /// <summary>Значок біля годинника. Колір показує стан: сірий, помаранчевий, зелений.</summary>
    internal sealed class TrayIcon : IDisposable
    {
        public static readonly Color Idle = Color.Gray, Busy = Color.DarkOrange, Active = Color.SeaGreen;

        private readonly NotifyIcon _icon = new NotifyIcon();
        private readonly ToolStripMenuItem _toggle = new ToolStripMenuItem();
        private readonly Dictionary<Color, Icon> _icons = new Dictionary<Color, Icon>();

        public TrayIcon(Action open, Action toggle, Action exit)
        {
            var menu = new ContextMenuStrip();
            var show = new ToolStripMenuItem("Відкрити", null, delegate { open(); });
            show.Font = new Font(show.Font, FontStyle.Bold);
            menu.Items.Add(show);
            _toggle.Click += delegate { toggle(); };
            menu.Items.Add(_toggle);
            menu.Items.Add(new ToolStripSeparator());
            menu.Items.Add("Вийти", null, delegate { exit(); });
            _icon.ContextMenuStrip = menu;
            _icon.MouseClick += (s, e) => { if (e.Button == MouseButtons.Left) open(); };
            _icon.BalloonTipClicked += delegate { open(); };
        }

        public void Update(Color color, string status, string toggleText)
        {
            _toggle.Text = toggleText;
            string text = "BtMic: " + status;
            _icon.Text = text.Length > 63 ? text.Substring(0, 62) + "…" : text; // обмеження Windows
            Icon icon;
            if (!_icons.TryGetValue(color, out icon)) _icons[color] = icon = Draw(color);
            _icon.Icon = icon;
            _icon.Visible = true;
        }

        public void Notify(string text)
        {
            _icon.ShowBalloonTip(5000, "BtMic", text, ToolTipIcon.Info);
        }

        public void Dispose()
        {
            _icon.Visible = false; // інакше значок висить, доки на нього не навести мишку
            _icon.Dispose();
        }

        // Кольорів лише три, і кожен малюється один раз, тож HICON не накопичуються.
        private static Icon Draw(Color color)
        {
            using (var bitmap = new Bitmap(32, 32))
            {
                using (Graphics g = Graphics.FromImage(bitmap))
                using (var back = new SolidBrush(color))
                using (var thick = new Pen(Color.White, 8) { StartCap = LineCap.Round, EndCap = LineCap.Round })
                using (var thin = new Pen(Color.White, 2.5f))
                {
                    g.SmoothingMode = SmoothingMode.AntiAlias;
                    g.FillEllipse(back, 0, 0, 31, 31);
                    g.DrawLine(thick, 16, 10, 16, 15);
                    g.DrawArc(thin, 9, 8, 14, 14, 0, 180);
                    g.DrawLine(thin, 16, 22, 16, 27);
                }
                return Icon.FromHandle(bitmap.GetHicon());
            }
        }
    }
}
