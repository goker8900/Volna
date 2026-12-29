import hashlib, tempfile, unittest
from unittest.mock import Mock, patch
from pathlib import Path
import reactions, updates

class Studio(unittest.TestCase):
    def test_wave(self):
        client=Mock()
        self.assertTrue(reactions.feedback(client,'2,2','tune'))
        client.rotor_station_settings2.assert_called_once_with('user:onyourwave','calm','discover',language='any',timeout=12)

    def test_update(self):
        data=b'Volna test payload'
        base='https://github.com/goker8900/Volna-Downloads/releases/download/'
        asset={'browser_download_url':base+'v2.1.0/Volna.exe','digest':'sha256:'+hashlib.sha256(data).hexdigest()}
        release={'tag_name':'v2.1.0','draft':False,'prerelease':False,'assets':[asset]}
        with tempfile.TemporaryDirectory() as tmp, patch.object(updates,'os') as system, patch.object(Path,'home',return_value=Path(tmp)),patch.object(updates.requests,'get') as get:
            system.name='nt'
            get.return_value.json.return_value=[release]
            get.return_value.__enter__.return_value.iter_content.return_value=[b'broken']
            with self.assertRaises(ValueError):updates.check('2.0.0')
            self.assertFalse(list(Path(tmp).rglob('*.exe')))
            get.return_value.__enter__.return_value.iter_content.return_value=[data]
            updates.check('2.0.0')
            self.assertEqual((Path(tmp)/'Downloads'/'Volna-v2.1.0.exe').read_bytes(),data)

    @patch.object(updates.requests,'get')
    @patch.object(updates,'os')
    def test_release_sources(self,system,get):
        system.name='posix'
        def response(repo,tag):
            url=f'https://github.com/goker8900/{repo}/releases/download/{tag}/Volna.exe'
            r=Mock()
            r.json.return_value=[dict(tag_name=tag,draft=False,prerelease=False,
                                      assets=[dict(browser_download_url=url)])]
            return r
        new=response('Volna','v2.2.0')
        old=response('Volna-Downloads','v2.1.0')
        offline=updates.requests.Timeout()
        get.side_effect=[new,old,offline,old,new,offline,offline,offline]
        for tag in ('v2.2.0','v2.1.0','v2.2.0'):
            self.assertIn(tag,updates.check('2.0.0'))
        self.assertIn('Не удалось',updates.check('2.0.0'))

    @patch('urllib.request.urlopen')
    def test_timed_text(self, fetch):
        from stream import timed_text
        from yandex_music.exceptions import NotFoundError
        client = Mock()
        client.tracks_lyrics.return_value.download_url = 'https://example.invalid/text'
        fetch.return_value.__enter__.return_value.read.return_value = b'[00:01.00] demo'
        self.assertEqual(timed_text(client, '123'), {'lyrics':'[00:01.00] demo'})
        client.tracks_lyrics.assert_called_once_with('123', format_='LRC', timeout=6)
        client.tracks_lyrics.side_effect = NotFoundError('missing')
        self.assertEqual(timed_text(client, '124'), {'lyrics':''})
        fetch.assert_called_once()
