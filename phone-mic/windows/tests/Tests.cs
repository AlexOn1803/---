// Перевірки без Bluetooth і звукової карти: dotnet run --project tests
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Threading;
using BtMic;

static class Tests
{
    static int _failed;

    static void Check(bool ok, string name)
    {
        Console.WriteLine((ok ? "ok    " : "FAIL  ") + name);
        if (!ok) _failed++;
    }

    static byte[] Sine(int rate, int samples, ref long pos)
    {
        var b = new byte[samples * 2];
        for (int i = 0; i < samples; i++, pos++)
            BitConverter.GetBytes((short)(10000 * Math.Sin(2 * Math.PI * 440 * pos / rate))).CopyTo(b, i * 2);
        return b;
    }

    // Найбільша зміна між сусідніми семплами: клацання і розриви дають великий стрибок.
    static int MaxJump(IList<short> s)
    {
        int max = 0;
        for (int i = 1; i < s.Count; i++) max = Math.Max(max, Math.Abs(s[i] - s[i - 1]));
        return max;
    }

    // Годинник телефону відрізняється від ПК: 10 хвилин звуку без розривів і росту затримки.
    static void Drift(double phoneSpeed)
    {
        const int rate = 24000, block = 240;
        var jb = new JitterBuffer(rate, 60);
        var random = new Random(1);
        long pos = 0;
        double due = 0;
        var tail = new List<short>();
        int lo = int.MaxValue, hi = 0;
        var o = new short[block];
        for (int t = 0; t < 60000; t++)
        {
            due += block * phoneSpeed;
            // шматки по 20 мс, інколи запізнюються до ~30 мс
            while (due >= 480 && (random.Next(3) != 0 || due > 1200)) { jb.Write(Sine(rate, 480, ref pos), 0, 960); due -= 480; }
            jb.Read(o, block);
            if (t > 1000) { tail.AddRange(o); lo = Math.Min(lo, jb.Count); hi = Math.Max(hi, jb.Count); }
        }
        int jump = MaxJump(tail);
        Check(jump < 1300 && hi < rate / 5, $"дрейф {phoneSpeed}: стрибок {jump}, буфер {lo * 1000 / rate}..{hi * 1000 / rate} мс");
    }

    static void Overflow()
    {
        var jb = new JitterBuffer(24000, 60);
        long pos = 0;
        jb.Write(Sine(24000, 24000 * 3, ref pos), 0, 24000 * 6);
        Check(jb.Count <= 24000 * 260 / 1000, "3 с накопичених даних не стають затримкою");
    }

    static void Underrun()
    {
        var jb = new JitterBuffer(24000, 60);
        long pos = 0;
        jb.Write(Sine(24000, 2400, ref pos), 0, 4800);
        var o = new short[240];
        for (int i = 0; i < 50; i++) jb.Read(o, 240);
        Check(o.All(x => x == 0), "без даних іде тиша");
        jb.Write(Sine(24000, 2400, ref pos), 0, 4800);
        jb.Read(o, 240);
        Check(o.Any(x => x != 0), "після паузи звук відновлюється");
    }

    sealed class Tcp : ITransport
    {
        readonly int _port; TcpClient _c;
        public Tcp(int port) { _port = port; }
        public Stream Connect() { _c = new TcpClient(); _c.Connect(IPAddress.Loopback, _port); return _c.GetStream(); }
        public void Abort() { _c?.Close(); }
    }

    sealed class FakeOutput : IDisposable
    {
        readonly Timer _t;
        public FakeOutput(int rate, Action<short[]> fill, List<short> sink)
        {
            var b = new short[rate / 100];
            long start = Environment.TickCount64, blocks = 0;
            _t = new Timer(_ =>
            {
                lock (sink) for (; blocks < (Environment.TickCount64 - start) / 10; blocks++) { fill(b); sink.AddRange(b); }
            }, null, 0, 5);
        }
        public void Dispose() { _t.Dispose(); }
    }

    static void Send(NetworkStream s, string magic, int rate, int ms)
    {
        var header = new byte[12];
        Encoding.ASCII.GetBytes(magic).CopyTo(header, 0);
        BitConverter.GetBytes(rate).CopyTo(header, 4);
        s.Write(header, 0, 12);
        long pos = 0;
        for (int i = 0; i < ms / 20; i++)
        {
            byte[] chunk = Sine(rate, rate / 50, ref pos);
            s.Write(chunk, 0, 333); // непарний розріз: семпл приходить двома частинами
            Thread.Sleep(3);
            s.Write(chunk, 333, chunk.Length - 333);
            Thread.Sleep(15);
        }
    }

    static bool Wait(Func<bool> f)
    {
        for (int i = 0; i < 300; i++) { if (f()) return true; Thread.Sleep(10); }
        return false;
    }

    static void EndToEnd()
    {
        var listener = new TcpListener(IPAddress.Loopback, 0);
        listener.Start();
        var sink = new List<short>();
        var states = new List<string>();
        Func<string> all = () => { lock (states) return string.Join(" ", states); };
        var r = new MicReceiver(new Tcp(((IPEndPoint)listener.LocalEndpoint).Port),
            (rate, fill, failed) => new FakeOutput(rate, fill, sink), 60) { RetryDelayMs = 50 };
        r.StateChanged += (_, s, d) => { lock (states) states.Add(s.ToString()); };
        r.Start();

        using (var c = listener.AcceptTcpClient()) Send(c.GetStream(), "BTM1", 16000, 1000);
        List<short> got;
        lock (sink) got = sink.SkipWhile(x => x == 0).Take(8000).ToList();
        Check(got.Max() > 9000 && MaxJump(got) < 1900, $"звук дійшов цілим (стрибок {MaxJump(got)})");

        using (var c = listener.AcceptTcpClient())
        {
            try { Send(c.GetStream(), "XXXX", 16000, 20); }
            catch (IOException) { /* програма має право одразу закрити таке з'єднання */ }
        }
        using (var c = listener.AcceptTcpClient())
        {
            Send(c.GetStream(), "BTM1", 48000, 100);
            Check(Wait(() => all().EndsWith("Streaming")), "перепідключення після розриву і хибного заголовка");
            r.Stop();
            Check(Wait(() => all().EndsWith("Stopped")), "Stop перериває читання");
        }
        Console.WriteLine("      " + all());
    }

    static void OutputFailure()
    {
        var listener = new TcpListener(IPAddress.Loopback, 0);
        listener.Start();
        string error = null;
        var r = new MicReceiver(new Tcp(((IPEndPoint)listener.LocalEndpoint).Port), (rate, fill, failed) =>
        {
            new Thread(() => { Thread.Sleep(50); failed(new IOException("карта зникла")); }).Start();
            return new MemoryStream();
        }, 60);
        r.StateChanged += (_, s, d) => { if (s == MicState.Waiting) error = d; };
        r.Start();
        using (var c = listener.AcceptTcpClient())
        {
            c.GetStream().Write(new byte[] { 66, 84, 77, 49, 0x80, 0x3e, 0, 0, 0, 0, 0, 0 }, 0, 12);
            Check(Wait(() => error != null) && error == "карта зникла", "помилка аудіопристрою доходить до користувача");
        }
        r.Stop();
    }

    static int Main()
    {
        Drift(1.0); Drift(1.001); Drift(0.999);
        Overflow(); Underrun(); EndToEnd(); OutputFailure();
        return _failed == 0 ? 0 : 1;
    }
}
