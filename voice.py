"""Offline speech recognition. Only command identifiers leave this process."""
import os,sys,subprocess,select,json,time
from vosk import Model,KaldiRecognizer,SetLogLevel

COMMANDS={
 'стоп':'pause','пауза':'pause','останови музыку':'pause','продолжай':'play','включи музыку':'play',
 'пропусти':'next','дальше':'next','следующий':'next','следующий трек':'next','назад':'prev','предыдущий трек':'prev',
 'громче':'up','тише':'down','погромче':'up','потише':'down',
 'лайк':'like','дизлайк':'dislike',
 'не нравится':'dislike','не рекомендовать':'dislike','моя волна':'wave','включи волну':'wave','под водой':'water','включи под водой':'water','обычный звук':'dry','выключи под водой':'dry'
}
def new_model():
    SetLogLevel(-1)
    model=Model('vosk-model-small-ru-0.22')
    r=KaldiRecognizer(model,16000,json.dumps([*COMMANDS,'[unk]'],ensure_ascii=False))
    r.SetWords(True)
    return r

def parse(result):
    text=result.get('text','')
    words=result.get('result',[])
    if text not in COMMANDS or not words:return
    if text in ('не рекомендовать','не нравится') and min(w['conf'] for w in words)>=.75:return 'dislike'
    if min(w['conf'] for w in words)<(.97 if COMMANDS[text] in ('like','dislike') else .84) or words[-1]['end']-words[0]['start']>2.8:return
    return COMMANDS[text]

def listen():
    rec=new_model()
    if os.name == 'nt':
        import threading, sounddevice
        stop = threading.Event()
        def watch():
            sys.stdin.buffer.read(1)
            stop.set()
        threading.Thread(target=watch, daemon=True).start()
        with sounddevice.RawInputStream(samplerate=16000, channels=1, dtype='int16') as mic:
            last = 0
            print('ready', flush=True)
            while not stop.is_set():
                chunk, _ = mic.read(1600)
                if rec.AcceptWaveform(bytes(chunk)):
                    action = parse(json.loads(rec.Result()))
                    if action and time.monotonic() - last > 1.3:
                        print(action, flush=True)
                        last = time.monotonic()
        return
    if select.select([0],[],[],0)[0]:return
    device=subprocess.check_output(['pactl','get-default-source'],text=True).strip()
    if not device or device.endswith('.monitor'):raise RuntimeError('No microphone')
    p=subprocess.Popen(['parec','--device='+device,'--client-name=Volna','--stream-name=Голосовые команды Volna','--raw','--format=s16le','--rate=16000','--channels=1','--latency-msec=80'],stdout=subprocess.PIPE,stdin=subprocess.DEVNULL)
    try:
        last=0;ready=False
        while True:
            fds=select.select([0,p.stdout],[],[],1)[0]
            if 0 in fds:break
            if p.stdout not in fds:continue
            chunk=os.read(p.stdout.fileno(),4000)
            if not chunk:break
            if not ready:print('ready',flush=True);ready=True
            if rec.AcceptWaveform(chunk):
                action=parse(json.loads(rec.Result()))
                if action and time.monotonic()-last>1.3:
                    print(action,flush=True)
                    last=time.monotonic()
    finally:
        p.terminate();p.wait(timeout=2)
if __name__=='__main__':listen()
