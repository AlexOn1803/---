using System;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows.Forms;

namespace BtMic
{
    internal static class Program
    {
        [DllImport("user32.dll")]
        private static extern bool AllowSetForegroundWindow(int processId);

        [STAThread]
        private static void Main()
        {
            bool first;
            using (var show = new EventWaitHandle(false, EventResetMode.AutoReset, @"Local\BtMic.Show", out first))
            {
                if (!first)
                {
                    // програма вже працює (можливо, у треї): просимо її показати вікно
                    AllowSetForegroundWindow(-1);
                    show.Set();
                    return;
                }
                Application.EnableVisualStyles();
                Application.SetCompatibleTextRenderingDefault(false);
                var form = new MainForm();
                RegisteredWaitHandle wait = null;
                form.HandleCreated += delegate
                {
                    if (wait == null)
                        wait = ThreadPool.RegisterWaitForSingleObject(show,
                            delegate { form.OpenFromAnyThread(); }, null, Timeout.Infinite, false);
                };
                Application.Run(form);
                if (wait != null) wait.Unregister(null);
            }
        }
    }
}
