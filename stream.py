from net import ReadRetry
"""Resolve a playback session for the signed-in Yandex Music subscriber."""
import json,sys,re
from yandex_music import Client

def track_cover(t):
    return (t.cover_uri or getattr(t, 'og_image', None)
            or next((a.cover_uri for a in (t.albums or []) if a.cover_uri), ''))

def timed_text(client, track_id):
    from yandex_music.exceptions import NotFoundError
    try:
        info = client.tracks_lyrics(str(track_id), format_='LRC', timeout=6)
    except NotFoundError:
        return {'lyrics': ''}
    if not info or not info.download_url:
        return {'lyrics': ''}
    if not info.download_url.startswith('https://'):
        raise ValueError()
    import urllib.request
    with urllib.request.urlopen(info.download_url, timeout=6) as response:
        data = response.read(1_000_000)
    if len(data) >= 1_000_000:
        raise ValueError()
    return {'lyrics': data.decode('utf-8-sig')}

def resolve():
    arg=json.load(sys.stdin)
    c=Client(arg['token'],request=ReadRetry())
    if not arg['token']:raise ValueError()
    if 'lyrics' in arg:return timed_text(c,arg['lyrics'])
    title,artist,track_id,duration=arg['track'][:4]
    if len(arg['track'])>=6:
        cover,artist=arg['track'][4:6]
        if not cover:
            try: cover=track_cover(c.tracks(str(track_id),timeout=4)[0])
            except Exception: pass
    else:
        t=c.tracks(str(track_id),timeout=10)[0]
        title,artist,cover=t.title,', '.join(a.name for a in t.artists),track_cover(t)
    options=[x for x in c.tracks_download_info(track_id,timeout=10) if not x.preview and x.codec=='mp3']
    if not options:return {'error':'Полная запись недоступна на этом аккаунте'}
    opt=max(options,key=lambda o:o.bitrate_in_kbps)
    cover=(cover or '').removeprefix('https://').removeprefix('http://').lstrip('/')
    data={'id':str(track_id),'name':title,'artist':artist,'quality':opt.bitrate_in_kbps,'art':'https://'+cover.replace('%%','400x400') if cover else ''}
    if not arg.get('metadata_only'):
        link=opt.get_direct_link(timeout=10)
        if not link.startswith('https://'):raise ValueError()
        data['url']=link
    return data
if __name__ == '__main__':
    try:print(json.dumps(resolve()))
    except Exception:print(json.dumps({'error':'Не удалось открыть трек. Проверь подключение и вход в Яндекс.'}))
