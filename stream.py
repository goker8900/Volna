from net import ReadRetry
"""Resolve a playback session for the signed-in Yandex Music subscriber."""
import json,sys,re
from yandex_music import Client

def norm(s):
    return ''.join(x for x in s.casefold().replace('ё','е') if x.isalnum())

def track_cover(t):
    return (t.cover_uri or getattr(t, 'og_image', None)
            or next((a.cover_uri for a in (t.albums or []) if a.cover_uri), ''))

def resolve():
    arg=json.load(sys.stdin)
    c=Client(arg['token'],request=ReadRetry())
    if not arg['token']:raise ValueError()
    title,artist,track_id,duration=arg['track'][:4]
    if arg['catalog']:
        items=c.search(f'{artist} {title}',type_='track',timeout=10).tracks.results
        matches=[t for t in items if norm(t.title)==norm(title) and any(norm(a.name)==norm(artist) for a in t.artists) and (not duration or abs(t.duration_ms-duration)<8500)]
        if not matches:return {'error':'Нет точного совпадения'}
        t=min(matches,key=lambda t:abs(t.duration_ms-(duration or 0)))
        track_id,title,artist,cover=t.id,t.title,', '.join(a.name for a in t.artists),track_cover(t)
    elif len(arg['track'])>=6:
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
try:print(json.dumps(resolve()))
except Exception:print(json.dumps({'error':'Не удалось открыть трек. Проверь подключение и вход в Яндекс.'}))
