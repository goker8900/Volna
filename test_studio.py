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
