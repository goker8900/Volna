from net import ReadRetry
"""Keep account identifiers separate from the secrets in the system credential store."""
import json,sys,os,subprocess as sp
from pathlib import Path
from yandex_music import Client
root=Path.home()/'.config/VolnaLocal'
index=root/'accounts.json'
def read():
    if not index.exists():return {'active':'music','profiles':{}}
    return json.loads(index.read_text())
def write(data):
    root.mkdir(exist_ok=True,parents=True)
    tmp=index.with_suffix('.tmp')
    tmp.write_text(json.dumps(data,ensure_ascii=False))
    tmp.chmod(0o600)
    os.replace(tmp,index)
def secret(key):
    if os.name == 'nt':
        import win32cred, pywintypes
        try:
            item = win32cred.CredRead('Volna/' + key, win32cred.CRED_TYPE_GENERIC)
        except pywintypes.error as exc:
            if exc.winerror == 1168:
                return ''
            raise
        return item['CredentialBlob'].decode('utf-8')
    return sp.run(['secret-tool','lookup','application','volna-local','account',key],capture_output=True,text=True,timeout=20).stdout.strip()
def identify(token):
    account=Client(token,request=ReadRetry()).account_status(timeout=10).account
    uid=str(account.uid)
    if not uid.isdecimal():raise ValueError()
    return uid, str(account.display_name or account.login or 'Яндекс '+uid[-4:])[:45]
def migrate():
    data=read()
    if 'music' not in data['profiles']:
        old=secret('music')
        if old:
            uid,name=identify(old)
            data['profiles']['music']={'uid':uid,'name':name}
            write(data)
    return data
def add(token):
    uid,name=identify(token)
    data=migrate()
    key=next((k for k,v in data['profiles'].items() if v['uid']==uid),'ya-'+uid)
    if os.name == 'nt':
        import win32cred
        win32cred.CredWrite(dict(Type=win32cred.CRED_TYPE_GENERIC,
            TargetName='Volna/' + key, UserName=key, CredentialBlob=token.encode('utf-8'),
            Persist=win32cred.CRED_PERSIST_LOCAL_MACHINE), 0)
    else:
        sp.run(['secret-tool','store','--label=Volna • '+name,'application','volna-local','account',key],input=token,text=True,check=True,timeout=30)
    data['profiles'][key]={'uid':uid,'name':name}
    write(data)
    return key
if __name__=='__main__':print(len(migrate()['profiles']))
