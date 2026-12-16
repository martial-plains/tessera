import re,os,shutil
from playwright.sync_api import sync_playwright
exec(open('make.py').read().split("open('tessera-icon.svg'")[0])
R='/tmp/up/crate-rs'
os.makedirs(f'{R}/web/icons',exist_ok=True)
shutil.copy('tessera-icon.svg',f'{R}/web/icons/icon.svg')
shutil.copy('tessera-icon.svg','/home/claude/tessera-icon.svg')
def png(svg,out,px,bg=None):
    with sync_playwright() as w:
        b=w.chromium.launch();p=b.new_page(viewport={'width':px,'height':px})
        p.set_content(f'<body style="margin:0;background:{bg or "transparent"}"><img src="data:image/svg+xml;base64,__B64__" width={px} height={px} style="display:block">'.replace('__B64__',__import__('base64').b64encode(open(svg,'rb').read()).decode()))
        p.wait_for_timeout(300);p.screenshot(path=out,omit_background=bg is None);b.close()
png('tessera-icon.svg',f'{R}/web/icons/icon-512.png',512)
png('tessera-icon.svg',f'{R}/web/icons/icon-192.png',192)
png('tessera-icon-fullbleed.svg',f'{R}/web/icons/apple-touch-icon.png',180)
png('tessera-icon.svg','/tmp/ha/tessera-home-assistant/tessera/icon.png',128)
# HA logo: the icon centred on a 300 x 100 transparent card
from PIL import Image
ic=Image.open('/tmp/ha/tessera-home-assistant/tessera/icon.png').resize((100,100),Image.LANCZOS)
lg=Image.new('RGBA',(300,100),(0,0,0,0));lg.paste(ic,(100,0),ic);lg.save('/tmp/ha/tessera-home-assistant/tessera/logo.png')
# Android adaptive icon: the tiles as a vector, centred in the 66 dp safe zone
size=(1024-2*150-4*26)/5;s=66/724
def col(t):
    stops=[(0,(0xff,0xff,0xff)),(.55,(0xec,0xec,0xec)),(1,(0xc4,0xc4,0xc4))]
    for (a,ca),(b,cb) in zip(stops,stops[1:]):
        if t<=b:
            k=(t-a)/(b-a);return '#%02X%02X%02X'%tuple(round(ca[i]+(cb[i]-ca[i])*k) for i in range(3))
    return '#C4C4C4'
def tile(x,y,w,r,rot=0):
    return f"M{x+r:.2f},{y:.2f}H{x+w-r:.2f}A{r:.2f},{r:.2f} 0 0 1 {x+w:.2f},{y+r:.2f}V{y+w-r:.2f}A{r:.2f},{r:.2f} 0 0 1 {x+w-r:.2f},{y+w:.2f}H{x+r:.2f}A{r:.2f},{r:.2f} 0 0 1 {x:.2f},{y+w-r:.2f}V{y+r:.2f}A{r:.2f},{r:.2f} 0 0 1 {x+r:.2f},{y:.2f}Z"
paths=[]
for r_ in range(5):
    for c in range(5):
        x=21+(c*(size+26))*s;y=21+(r_*(size+26))*s;w=size*s;rad=34*s
        gx,gy=150+c*(size+26)+size/2,150+r_*(size+26)+size/2
        t=((gx-150)-(gy-874))/(2*724)
        if (c,r_) in NOTE:
            if (c,r_)==(4,1): x+=1.0;y-=0.7
            paths.append(f'  <path android:fillColor="{col(max(0,min(1,t)))}" android:pathData="{tile(x,y,w,rad)}"/>')
        else:
            paths.append(f'  <path android:fillColor="#FFFFFF" android:fillAlpha="0.07" android:pathData="{tile(x,y,w,rad)}"/>')
open(f'{R}/android/res/drawable/mark.xml','w').write('<vector xmlns:android="http://schemas.android.com/apk/res/android" android:width="108dp" android:height="108dp" android:viewportWidth="108" android:viewportHeight="108">\n'+'\n'.join(paths)+'\n</vector>\n')
open(f'{R}/android/res/values/colors.xml','w').write('<resources><color name="back">#0E0E0E</color></resources>\n')
# status-bar / notification note: one colour, the lit tiles only
n=[]
u=24/ (5*size+4*26)*0.82;off=(24-(5*size+4*26)*u)/2
for (c,r_) in sorted(NOTE):
    x=off+c*(size+26)*u;y=off+r_*(size+26)*u
    n.append(f'  <path android:fillColor="#FFFFFF" android:pathData="{tile(x,y,size*u,34*u)}"/>')
open(f'{R}/android/res/drawable/note.xml','w').write('<vector xmlns:android="http://schemas.android.com/apk/res/android" android:width="24dp" android:height="24dp" android:viewportWidth="24" android:viewportHeight="24">\n'+'\n'.join(n)+'\n</vector>\n')
print('done')
