# Phone Mirror helper.
#  Virtual camera: the phone's camera goes straight to the "OBS Virtual Camera" device (Discord, Zoom, Teams...),
#  no window. The virtual camera stays open the whole time: if the phone locks, the cable wiggles or a setting
#  changes, only the phone side restarts and the picture comes back by itself.
#  --screen-off-only: just keeps the phone's screen black (panel off) while its camera is used elsewhere.
# UDP commands on 127.0.0.1:<cmd-port>: "zoom N", "torch 0|1", "screen 0|1", "cfg <json list of args>", "quit"
import argparse, json, os, random, socket, subprocess, sys, threading, time

def say(*a):
    print(*a, flush=True)

def parser():
    ap = argparse.ArgumentParser()
    ap.add_argument('--adb', required=True)
    ap.add_argument('--server', required=True)
    ap.add_argument('--serial', required=True)
    ap.add_argument('--camera-id', default='')
    ap.add_argument('--facing', default='back')
    ap.add_argument('--size', default='')
    ap.add_argument('--ar', default='')
    ap.add_argument('--fps', default='30')
    ap.add_argument('--zoom', default='')
    ap.add_argument('--codec', default='h265')
    ap.add_argument('--bitrate', default='20000000')
    ap.add_argument('--torch', default='0')
    ap.add_argument('--stay-awake', default='1')
    ap.add_argument('--screen-off', default='0')
    ap.add_argument('--cmd-port', default='27999')
    ap.add_argument('--rot', default='0')
    ap.add_argument('--mirror', default='0')
    ap.add_argument('--screen-off-only', action='store_true')
    return ap

o = parser().parse_args()
if not o.screen_off_only:
    # imported before any thread starts (importing while other threads run can lock up)
    try:
        import av, numpy as np, pyvirtualcam
        from pyvirtualcam import PixelFormat
        from av.codec.hwaccel import HWAccel
    except Exception as e:
        say('ERROR missing parts:', e); sys.exit(2)
NOWIN = 0x08000000
def adb(*args):
    try: return subprocess.run([o.adb, '-s', o.serial, *args], capture_output=True, text=True, creationflags=NOWIN, timeout=15).stdout
    except Exception: return ''

class Session:
    """one scrcpy-server run on the phone"""
    def __init__(self, opts, want_video):
        self.scid = '%08x' % random.randint(1, 0x7FFFFFFF)
        self.port = random.randint(27200, 27999)
        # the phone deletes the server file when a run ends, so it's copied again every time
        adb('push', o.server, '/data/local/tmp/scrcpy-server.jar')
        adb('forward', 'tcp:%d' % self.port, 'localabstract:scrcpy_' + self.scid)
        self.proc = subprocess.Popen([o.adb, '-s', o.serial, 'shell', 'CLASSPATH=/data/local/tmp/scrcpy-server.jar',
                                      'app_process', '/', 'com.genymobile.scrcpy.Server', '5.0.1', 'scid=' + self.scid,
                                      'log_level=info', 'tunnel_forward=true', 'cleanup=true', *opts],
                                     stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, creationflags=NOWIN)
        threading.Thread(target=self._log, daemon=True).start()
        self.first = self._connect(True)
        self.control = self._connect(False) if (self.first and want_video) else self.first
        self.video = self.first if want_video else None
        self.lock = threading.Lock()
    def _log(self):
        for line in self.proc.stdout:
            line = line.strip()
            if 'ERROR' in line or 'Exception' in line: say('ERROR', line)
    def _connect(self, dummy):
        for _ in range(100):
            if self.proc.poll() is not None: return None
            try:
                s = socket.create_connection(('127.0.0.1', self.port), timeout=2)
                if not dummy: s.settimeout(None); return s
                if s.recv(1): s.settimeout(None); return s
                s.close()
            except OSError: pass
            time.sleep(0.1)
        return None
    def ok(self): return self.first is not None
    def send(self, b):
        if not self.control: return
        with self.lock:
            try: self.control.sendall(bytes(b))
            except OSError: pass
    def close(self):
        for s in (self.video, self.control):
            try: s and s.close()
            except OSError: pass
        try: self.proc.kill()
        except Exception: pass
        # make sure the phone side really ends too, or it keeps the camera busy for the next start
        adb('shell', 'pkill', '-f', 'scid=' + self.scid)
        adb('forward', '--remove', 'tcp:%d' % self.port)

adb('push', o.server, '/data/local/tmp/scrcpy-server.jar')
# a camera left open by an earlier run that didn't end cleanly would block this one
adb('shell', 'pkill', '-f', 'video_source=camera')

# ---------- keeping the phone screen black (panel off, the phone itself stays awake so its camera keeps working) ----------
screen = {'s': None, 'want': o.screen_off == '1'}
def screen_session():
    while True:
        if screen['want'] and (screen['s'] is None or screen['s'].proc.poll() is not None):
            s = Session(['video=false', 'audio=false', 'control=true', 'stay_awake=true'], False)
            if s.ok():
                time.sleep(0.3); s.send([10, 0]); screen['s'] = s
            else: s.close()
        if not screen['want'] and screen['s'] is not None:
            screen['s'].send([10, 1]); time.sleep(0.2); screen['s'].close(); screen['s'] = None
        time.sleep(1)
threading.Thread(target=screen_session, daemon=True).start()
def set_screen(off):
    screen['want'] = off
    if off and screen['s'] is not None: screen['s'].send([10, 0])

state = {'session': None, 'restart': False, 'quit': False}
def commands():
    global o
    u = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    u.bind(('127.0.0.1', int(o.cmd_port)))
    while True:
        line = u.recv(65536).decode('utf-8', 'ignore').strip()
        p = line.split(' ', 1)
        if not p or not p[0]: continue
        cmd = p[0]
        if cmd == 'quit': state['quit'] = True; break
        s = state['session']
        if cmd == 'zoom' and s:
            n = int(p[1]); [s.send([19 if n > 0 else 20]) for _ in range(abs(n))]
        elif cmd == 'torch' and s: s.send([18, 1 if p[1] == '1' else 0])
        elif cmd == 'screen': set_screen(p[1] == '1')
        elif cmd == 'cfg':
            try:
                n = parser().parse_args(json.loads(p[1]))
                o = n; set_screen(o.screen_off == '1'); state['restart'] = True
                if state['session']: state['session'].close()
            except Exception as e: say('ERROR bad cfg', e)
    # put the screen back on and leave
    if screen['s'] is not None: screen['s'].send([10, 1]); time.sleep(0.2)
    os._exit(0)
threading.Thread(target=commands, daemon=True).start()

if o.screen_off_only:
    while True: time.sleep(3600)

def video_opts():
    v = ['video_source=camera', 'audio=false', 'control=true', 'video_codec=' + o.codec, 'video_bit_rate=' + o.bitrate,
         'camera_fps=' + o.fps, 'send_device_meta=false', 'send_frame_meta=false', 'send_stream_meta=false']
    v.append('camera_id=' + o.camera_id if o.camera_id else 'camera_facing=' + o.facing)
    if o.size: v.append('camera_size=' + o.size)
    elif o.ar: v.append('camera_ar=' + o.ar)
    if o.zoom and o.zoom != '1': v.append('camera_zoom=' + o.zoom)
    if o.torch == '1': v.append('camera_torch=true')
    if o.stay_awake == '1': v.append('stay_awake=true')
    rot = o.rot if o.rot in ('0', '90', '180', '270') else '0'
    if o.mirror == '1': v.append('capture_orientation=flip' + rot)
    elif rot != '0': v.append('capture_orientation=' + rot)
    return v

# ---------- the virtual camera: one fixed size for the whole time, the picture is fitted into it ----------
cam = None
canvas = None   # (w, h)
blank = None
last = {'frame': None, 't': 0.0}
cam_lock = threading.Lock()

def open_cam(w, h):
    global cam, canvas, blank
    cw, ch = max(w, h), min(w, h)   # always wide, like a webcam: a standing picture gets black bars, never stretched
    cw -= cw % 2; ch -= ch % 2
    cam = pyvirtualcam.Camera(width=cw, height=ch, fps=max(1, int(o.fps)), fmt=PixelFormat.NV12, backend='obs')
    canvas = (cw, ch)
    blank = np.empty((ch * 3 // 2, cw), np.uint8); blank[:ch] = 16; blank[ch:] = 128
    say('READY', cw, ch)

def fit(frame):
    cw, ch = canvas
    if (frame.width, frame.height) == (cw, ch):
        return frame.to_ndarray(format='nv12')
    sc = min(cw / frame.width, ch / frame.height)
    nw, nh = int(frame.width * sc) & ~1, int(frame.height * sc) & ~1
    small = frame.reformat(width=nw, height=nh, format='nv12').to_ndarray(format='nv12')
    out = blank.copy()
    x, y = ((cw - nw) // 2) & ~1, ((ch - nh) // 2) & ~1
    out[y:y + nh, x:x + nw] = small[:nh]
    out[ch + y // 2: ch + (y + nh) // 2, x:x + nw] = small[nh:nh + nh // 2]
    return out

def keepalive():
    # while the phone side is restarting (phone locked, cable, new settings) keep showing the last picture
    while True:
        time.sleep(0.2)
        with cam_lock:
            if cam is not None and last['frame'] is not None and time.time() - last['t'] > 0.4:
                cam.send(last['frame'])

threading.Thread(target=keepalive, daemon=True).start()

fails = 0
while not state['quit']:
    state['restart'] = False
    # a sleeping phone (power button) can't use its camera: wake it up (it can stay locked)
    # (waking also starts face unlock, which borrows a camera for a few seconds: wait it out)
    pw = adb('shell', 'dumpsys', 'power').split('mWakefulness=')
    if len(pw) > 1 and not pw[1].startswith('Awake'):
        adb('shell', 'input', 'keyevent', '224'); time.sleep(4)
    s = Session(video_opts(), True)
    if not s.ok():
        s.close(); fails += 1
        if fails == 1: say('WAIT phone not ready')
        time.sleep(min(5, 1 + fails)); continue
    state['session'] = s
    cname = 'hevc' if o.codec == 'h265' else 'h264'
    try:
        codec = av.CodecContext.create(cname, 'r', hwaccel=HWAccel(device_type='d3d11va', allow_software_fallback=True))
    except Exception:
        codec = av.CodecContext.create(cname, 'r')
    got = False
    # no picture for 3 s (phone locked with the power button, camera taken by another app): start over
    s.video.settimeout(3.0 if not got else 3.0)
    try:
        while True:
            data = s.video.recv(1 << 20)
            if not data: break
            for pkt in codec.parse(data):
                for frame in codec.decode(pkt):
                    with cam_lock:
                        if cam is None:
                            try: open_cam(frame.width, frame.height)
                            except Exception as e: say('NOVCAM', e); os._exit(4)
                        arr = fit(frame)
                        cam.send(arr)
                        last['frame'] = arr; last['t'] = time.time()
                    got = True
    except Exception:
        pass
    state['session'] = None
    s.close()
    fails = 0 if got else fails + 1
    # give the phone a moment to free the camera before opening it again
    time.sleep(0.8 if state['restart'] else 1.5)
