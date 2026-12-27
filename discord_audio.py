"""Report activity of Discord playback only. Never open a microphone."""
import json, os, subprocess, time, sys, array, select

PARENT = int(sys.argv[1]) if __name__=="__main__" and len(sys.argv)>1 else None
def alive():
    if PARENT is None:return True
    if os.name == 'nt':
        import psutil
        return psutil.pid_exists(PARENT)
    return os.getppid() == PARENT

def windows():
    from pycaw.pycaw import AudioUtilities, IAudioMeterInformation
    while alive():
        meters = []
        for s in AudioUtilities.GetAllSessions():
            try:
                if s.Process and 'discord' in s.Process.name().lower():
                    meters.append(s._ctl.QueryInterface(IAudioMeterInformation))
            except Exception:
                continue
        for _ in range(15):
            try:
                yield any(m.GetPeakValue() > .015 for m in meters)
            except Exception:
                yield False
                break
            time.sleep(.1)

def linux():
    while alive():
        inputs=json.loads(subprocess.check_output(['pactl','-f','json','list','sink-inputs'],timeout=4))
        stream=next((x for x in inputs if not x.get('corked') and not x.get('mute')
                     and 'discord' in str(x.get('properties',{})).lower()),None)
        if not stream:
            yield False
            time.sleep(.75)
            continue
        sink=next(s['name'] for s in json.loads(subprocess.check_output(['pactl','-f','json','list','sinks'],timeout=4)) if s['index']==stream['sink'])
        p=subprocess.Popen(['parec','--device='+sink+'.monitor','--monitor-stream='+str(stream['index']),'--format=s16le','--rate=8000','--channels=1','--latency-msec=90','--raw'],stdout=subprocess.PIPE)
        try:
            while alive() and select.select([p.stdout],[],[],.5)[0]:
                raw=os.read(p.stdout.fileno(),1600)
                if not raw:break
                yield max(map(abs,array.array('h',raw[:len(raw)//2*2])),default=0)>490
        finally:
            p.terminate()
            p.wait()
        yield False
        time.sleep(.12)

if __name__=='__main__':
    last=0
    state=False
    for loud in (windows() if os.name=='nt' else linux()):
        now=time.monotonic()
        if loud:last=now
        on=now-last<1.3
        if state!=on:
            print(int(on),flush=True)
            state=on
