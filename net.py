"""Reuse TLS connections for reads. Never retry updates to the account."""
import time
import requests
from yandex_music.utils.request import Request
from yandex_music.exceptions import TimedOutError,NetworkError

class ReadRetry(Request):
    def _request_wrapper(self,*args,**kwargs):
        if not args or args[0]!='GET':
            return super()._request_wrapper(*args,**kwargs)
        if not hasattr(self,'_volna_session'):
            self._volna_session=requests.Session()
        kwargs=self._prepare_kwargs(kwargs)
        kwargs['timeout']=(4,12)
        for i in range(5):
            try:
                response=self._volna_session.request(*args,**kwargs)
            except requests.Timeout as exc:
                if i==4:raise TimedOutError from exc
            except requests.ConnectionError as exc:
                if i==4:raise NetworkError(exc) from exc
            else:
                if response.status_code not in (502,503,504) or i==4:
                    if not 200<=response.status_code<300:
                        self._handle_error_response(response.status_code,response.content)
                    return response.content
            time.sleep(.25*(i+1))
