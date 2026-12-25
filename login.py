from yandex_music import Client
import subprocess as sp,time
client=Client()
code=client.request_device_code(device_name='Volna Linux')
print(code.user_code,flush=True)
end=time.monotonic()+code.expires_in
while time.monotonic()<end:
    time.sleep(max(code.interval,5))
    try: result=client.poll_device_token(code.device_code)
    except Exception:continue
    if result:
        from profiles import add
        print(add(result.access_token),flush=True)
        break
else:raise SystemExit(1)
