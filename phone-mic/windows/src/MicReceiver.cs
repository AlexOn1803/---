using System;
using System.IO;
using System.Text;
using System.Threading;

namespace BtMic
{
    /// <summary>Джерело з'єднання. Abort має перервати і Connect, і читання.</summary>
    public interface ITransport
    {
        Stream Connect();
        void Abort();
    }

    /// <summary>Відкриває звуковий вихід, який сам викликає fill для кожного блоку.</summary>
    public delegate IDisposable OpenOutput(int sampleRate, Action<short[]> fill, Action<Exception> failed);

    public enum MicState { Connecting, Streaming, Waiting, Stopped }

    /// <summary>
    /// Підключається до телефону, приймає звук і віддає його на вихід.
    /// Після розриву підключається знову, доки не викликано Stop. Об'єкт одноразовий.
    /// </summary>
    public sealed class MicReceiver
    {
        private readonly ITransport _transport;
        private readonly OpenOutput _open;
        private readonly int _latencyMs;
        private readonly ManualResetEvent _stop = new ManualResetEvent(false);
        private volatile int _level;
        private volatile float _gain = 1;

        /// <summary>Викликається з робочого потоку.</summary>
        public event Action<MicReceiver, MicState, string> StateChanged;

        public int RetryDelayMs = 2000;
        public int Level { get { return _level; } }
        public float Gain { set { _gain = value; } }

        public MicReceiver(ITransport transport, OpenOutput open, int latencyMs)
        {
            _transport = transport;
            _open = open;
            _latencyMs = latencyMs;
        }

        public void Start()
        {
            new Thread(Run) { IsBackground = true, Name = "btmic-receiver" }.Start();
        }

        public void Stop()
        {
            _stop.Set();
            _transport.Abort();
        }

        private bool Stopping { get { return _stop.WaitOne(0); } }

        private void Run()
        {
            while (!Stopping)
            {
                string error;
                try
                {
                    Report(MicState.Connecting, null);
                    using (Stream stream = _transport.Connect())
                        error = Receive(stream);
                }
                catch (Exception e)
                {
                    error = e.Message;
                }
                _level = 0;
                if (Stopping) break;
                Report(MicState.Waiting, error);
                _stop.WaitOne(RetryDelayMs);
            }
            Report(MicState.Stopped, null);
        }

        private string Receive(Stream stream)
        {
            var header = new byte[12];
            for (int n = 0; n < header.Length;)
            {
                int r = stream.Read(header, n, header.Length - n);
                if (r <= 0) return "Телефон закрив з'єднання";
                n += r;
            }
            int rate = BitConverter.ToInt32(header, 4);
            if (Encoding.ASCII.GetString(header, 0, 4) != "BTM1" || rate < 8000 || rate > 96000)
                return "Невідома відповідь телефону. Онови обидві програми";

            var jitter = new JitterBuffer(rate, _latencyMs);
            Exception outputError = null;
            Action<short[]> fill = block =>
            {
                jitter.Read(block, block.Length);
                ApplyGain(block);
            };
            Action<Exception> failed = e =>
            {
                outputError = e;
                _transport.Abort(); // розблокувати читання
            };

            using (_open(rate, fill, failed))
            {
                Report(MicState.Streaming, rate / 1000 + " кГц");
                var buffer = new byte[8192];
                int have = 0; // непарний байт, що лишився з минулого читання
                while (!Stopping)
                {
                    int r;
                    try
                    {
                        r = stream.Read(buffer, have, buffer.Length - have);
                    }
                    catch (Exception) when (outputError != null)
                    {
                        r = 0;
                    }
                    if (outputError != null) return outputError.Message;
                    if (r <= 0) return "Телефон закрив з'єднання";
                    have += r;
                    int even = have & ~1;
                    jitter.Write(buffer, 0, even);
                    if (have != even) buffer[0] = buffer[even];
                    have -= even;
                }
            }
            return null;
        }

        private void ApplyGain(short[] block)
        {
            float gain = _gain;
            int peak = 0;
            for (int i = 0; i < block.Length; i++)
            {
                int v = (int)Math.Max(-32768f, Math.Min(32767f, block[i] * gain));
                block[i] = (short)v;
                peak = Math.Max(peak, Math.Abs(v));
            }
            _level = peak * 100 / 32768;
        }

        private void Report(MicState state, string detail)
        {
            var handler = StateChanged;
            if (handler != null) handler(this, state, detail);
        }
    }
}
