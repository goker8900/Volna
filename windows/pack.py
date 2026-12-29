import zipfile,pathlib
with zipfile.ZipFile('payload.zip','w',zipfile.ZIP_DEFLATED,compresslevel=5) as z:
 for p in sorted(pathlib.Path('app').rglob('*')):
  if 'node_modules' in p.parts or p.name in ('node.exe','search.cjs'):continue
  if not p.is_file() or '__pycache__' in p.parts or p.name=='query.exe' or p.name.endswith(('.dll.a','.pyc','.chm')):continue
  if 'loaders' in p.parts and p.name not in ['libpixbufloader-png.dll','libpixbufloader-jpeg.dll','pixbufloader_svg.dll']:continue
  z.write(p,p.relative_to('app'))
