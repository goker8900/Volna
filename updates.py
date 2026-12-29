"""Stage a newer Windows build in the user's download folder. Never auto-run it."""
import os, re, sys, hashlib, tempfile
from pathlib import Path
import requests

def releases(repo):
    root=f'https://github.com/goker8900/{repo}/releases/download/'
    r=requests.get(f'https://api.github.com/repos/goker8900/{repo}/releases',timeout=10)
    r.raise_for_status()
    found=[]
    for release in r.json():
        tag=release['tag_name']
        match=re.fullmatch(r'v(\d+\.\d+\.\d+)(?:-win64)?',tag)
        if not match or release['prerelease'] or release['draft']:continue
        for a in release['assets']:
            if a['browser_download_url']==root+tag+'/Volna.exe':
                found.append((tuple(map(int,match[1].split('.'))),tag,a))
    return found

def check(current):
    found=[]
    unavailable=False
    for repo in ('Volna','Volna-Downloads'):
        try:
            found.extend(releases(repo))
        except (requests.RequestException, ValueError, KeyError, TypeError):
            unavailable=True
    if unavailable and not any(row[0]>tuple(map(int,current.split('.'))) for row in found):
        return 'Не удалось проверить все источники обновлений'
    if not found:return 'Стабильных выпусков пока нет'
    version,tag,a=max(found,key=lambda row:row[0])
    if version<=tuple(map(int,current.split('.'))):return 'Установлена последняя версия'
    if os.name!='nt':return 'Для Windows доступна Volna '+tag
    if not re.fullmatch('sha256:[0-9a-f]{64}',a.get('digest') or ''):raise ValueError()
    dest=Path.home()/'Downloads'/('Volna-'+tag+'.exe')
    dest.parent.mkdir(exist_ok=True)
    if dest.exists():return 'Проверь файл обновления в Загрузках'
    sha=hashlib.sha256()
    with tempfile.NamedTemporaryFile(dir=dest.parent,delete=False) as f:
        temp=Path(f.name)
    try:
        with requests.get(a['browser_download_url'],stream=True,timeout=30) as data,temp.open('wb') as out:
            data.raise_for_status()
            for chunk in data.iter_content(262144):
                out.write(chunk)
                sha.update(chunk)
        if 'sha256:'+sha.hexdigest()!=a['digest']:raise ValueError()
        temp.rename(dest)
        return 'Обновление в Загрузках · '+dest.name
    finally:
        temp.unlink(missing_ok=True)
if __name__=='__main__':print(check(sys.argv[1]))
