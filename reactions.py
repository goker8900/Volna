from net import ReadRetry
"""Read and update track feedback on the current Yandex Music account."""
import json,sys
from yandex_music import Client

def feedback(client,track,action):
    if action=='tune':
        m,d=map(int,track.split(','))
        if not client.rotor_station_settings2('user:onyourwave',('all','active','calm','fun','sad')[m],('default','favorite','discover','popular')[d],language='any',timeout=12):raise RuntimeError()
        return True
    if action=='read':
        out={}
        for vote,method in ((1,client.users_likes_tracks),(-1,client.users_dislikes_tracks)):
            result=method(timeout=12)
            if result is None:raise RuntimeError()
            out.update({str(t.id):vote for t in (result.tracks or [])})
        return out
    if not track.isdecimal():raise ValueError()
    methods={'like':client.users_likes_tracks_add,'unlike':client.users_likes_tracks_remove,
             'dislike':client.users_dislikes_tracks_add,'undislike':client.users_dislikes_tracks_remove}
    if not methods[action](track,timeout=12):raise RuntimeError()
    return True

if __name__=='__main__':
    try:
        req=json.load(sys.stdin)
        c=Client(req['token'],request=ReadRetry()).init()
        print(json.dumps(feedback(c,req['track'],req['action'])))
    except Exception:sys.exit(1)
