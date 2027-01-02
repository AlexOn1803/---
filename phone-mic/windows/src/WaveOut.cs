using System;
using System.Collections.Generic;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading;

namespace BtMic
{
    /// <summary>Відтворення моно PCM 16 біт на вибраний пристрій Windows (winmm).</summary>
    public sealed class WaveOut : IDisposable
    {
        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
        private struct Caps
        {
            public ushort Mid, Pid;
            public uint DriverVersion;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Name;
            public uint Formats;
            public ushort Channels, Reserved;
            public uint Support;
        }

        [StructLayout(LayoutKind.Sequential, Pack = 2)]
        private struct Format
        {
            public ushort Tag, Channels;
            public uint SamplesPerSec, AvgBytesPerSec;
            public ushort BlockAlign, BitsPerSample, Extra;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct Header
        {
            public IntPtr Data;
            public uint BufferLength, BytesRecorded;
            public IntPtr User;
            public uint Flags, Loops;
            public IntPtr Next, Reserved;
        }

        private const uint CallbackEvent = 0x50000;
        private const uint Done = 1;
        private const int BlockMs = 10, BlockCount = 6;

        [DllImport("winmm.dll")] private static extern uint waveOutGetNumDevs();
        [DllImport("winmm.dll", CharSet = CharSet.Unicode)]
        private static extern int waveOutGetDevCapsW(IntPtr id, out Caps caps, int size);
        [DllImport("winmm.dll")]
        private static extern int waveOutOpen(out IntPtr handle, uint id, ref Format format,
            IntPtr callback, IntPtr instance, uint flags);
        [DllImport("winmm.dll")] private static extern int waveOutPrepareHeader(IntPtr h, IntPtr header, int size);
        [DllImport("winmm.dll")] private static extern int waveOutUnprepareHeader(IntPtr h, IntPtr header, int size);
        [DllImport("winmm.dll")] private static extern int waveOutWrite(IntPtr h, IntPtr header, int size);
        [DllImport("winmm.dll")] private static extern int waveOutReset(IntPtr h);
        [DllImport("winmm.dll")] private static extern int waveOutClose(IntPtr h);

        public static List<string> Devices()
        {
            var names = new List<string>();
            uint count = waveOutGetNumDevs();
            for (uint i = 0; i < count; i++)
            {
                Caps caps;
                bool ok = waveOutGetDevCapsW((IntPtr)i, out caps, Marshal.SizeOf(typeof(Caps))) == 0;
                names.Add(ok ? caps.Name : "?"); // індекс у списку = номер пристрою
            }
            return names;
        }

        private readonly AutoResetEvent _event = new AutoResetEvent(false);
        private readonly Action<short[]> _fill;
        private readonly Action<Exception> _failed;
        private readonly Thread _thread;
        private readonly short[] _block;
        private readonly IntPtr _handle;
        private volatile bool _stopping;

        public WaveOut(string device, int rate, Action<short[]> fill, Action<Exception> failed)
        {
            int id = Devices().IndexOf(device);
            if (id < 0) throw new IOException("Не знайдено аудіопристрій «" + device + "»");
            _fill = fill;
            _failed = failed;
            _block = new short[rate * BlockMs / 1000];
            var format = new Format
            {
                Tag = 1, Channels = 1, SamplesPerSec = (uint)rate, AvgBytesPerSec = (uint)rate * 2,
                BlockAlign = 2, BitsPerSample = 16
            };
            Check(waveOutOpen(out _handle, (uint)id, ref format,
                _event.SafeWaitHandle.DangerousGetHandle(), IntPtr.Zero, CallbackEvent));
            _thread = new Thread(Play) { IsBackground = true, Priority = ThreadPriority.Highest, Name = "btmic-out" };
            _thread.Start();
        }

        public void Dispose()
        {
            _stopping = true;
            _event.Set();
            _thread.Join();
            _event.Dispose();
        }

        private void Play()
        {
            int headerSize = Marshal.SizeOf(typeof(Header));
            int flagsOffset = (int)Marshal.OffsetOf(typeof(Header), "Flags");
            int bytes = _block.Length * 2;
            var headers = new IntPtr[BlockCount];
            try
            {
                for (int i = 0; i < BlockCount; i++)
                {
                    IntPtr p = Marshal.AllocHGlobal(headerSize + bytes);
                    headers[i] = p;
                    Marshal.StructureToPtr(
                        new Header { Data = IntPtr.Add(p, headerSize), BufferLength = (uint)bytes }, p, false);
                    Check(waveOutPrepareHeader(_handle, p, headerSize));
                    Submit(p, headerSize);
                }
                int next = 0;
                while (!_stopping)
                {
                    if (((uint)Marshal.ReadInt32(headers[next], flagsOffset) & Done) == 0)
                    {
                        if (!_event.WaitOne(2000)) throw new IOException("Аудіопристрій перестав відповідати");
                        continue;
                    }
                    Submit(headers[next], headerSize);
                    next = (next + 1) % BlockCount;
                }
            }
            catch (Exception e)
            {
                if (!_stopping) _failed(e);
            }
            finally
            {
                waveOutReset(_handle);
                foreach (IntPtr p in headers)
                {
                    if (p == IntPtr.Zero) continue;
                    waveOutUnprepareHeader(_handle, p, headerSize);
                    Marshal.FreeHGlobal(p);
                }
                waveOutClose(_handle);
            }
        }

        private void Submit(IntPtr header, int headerSize)
        {
            _fill(_block);
            Marshal.Copy(_block, 0, IntPtr.Add(header, headerSize), _block.Length);
            Check(waveOutWrite(_handle, header, headerSize));
        }

        private static void Check(int result)
        {
            if (result != 0) throw new IOException("Помилка аудіопристрою (код " + result + ")");
        }
    }
}
