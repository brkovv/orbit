# Обложка, фон и значок Orbit Play: своё изображение, без чужих логотипов.
from PIL import Image, ImageDraw, ImageFilter, ImageFont
import math, os
here=os.path.dirname(os.path.abspath(__file__))
def back(w,h):
    s=Image.new('RGB',(w//4,h//4)); p=s.load(); W,H=s.size
    for y in range(H):
        for x in range(W):
            a=(x/W*0.55+y/H*0.45); d=math.exp(-(((x/W-.78)**2)*4+((y/H-.18)**2)*5)); e=math.exp(-(((x/W-.1)**2)*5+((y/H-.95)**2)*6))
            p[x,y]=tuple(int(max(0,min(255,v))) for v in (12+30*d+42*e-6*a, 20+92*d+22*e-8*a, 46+165*d+88*e-14*a))
    im=s.resize((w,h),Image.BICUBIC).convert('RGBA')
    k=2; g=Image.new('RGBA',(w*k,h*k)); q=ImageDraw.Draw(g)
    for i in range(7):
        pts=[(x,h*k*(.6+.035*i*math.sin(x/(w*k)*2.4+.6))+h*k*.06*math.sin(x/(w*k)*4.4+i*.16)) for x in range(0,w*k+8,8)]
        q.line(pts,fill=(170,205,255,58-6*i),width=2*k)
    return Image.alpha_composite(im,g.resize((w,h),Image.LANCZOS))
def paddle(z,solid=False):
    k=4; n=z*k; im=Image.new('RGBA',(n,n)); d=ImageDraw.Draw(im); u=n/100; c=(255,255,255,255)
    m=Image.new('L',(n,n)); q=ImageDraw.Draw(m)
    q.rounded_rectangle((16*u,28*u,84*u,62*u),17*u,fill=255)
    q.polygon([(17*u,44*u),(6*u,72*u),(20*u,79*u),(37*u,58*u)],fill=255); q.polygon([(83*u,44*u),(94*u,72*u),(80*u,79*u),(63*u,58*u)],fill=255)
    q.ellipse((5*u,63*u,22*u,80*u),fill=255); q.ellipse((78*u,63*u,95*u,80*u),fill=255)
    m=m.filter(ImageFilter.GaussianBlur(2.2*u)).point(lambda v:255 if v>127 else 0)
    im.paste(c,(0,0),m)
    ink=(24,62,140,255)
    d.rounded_rectangle((25*u,42.6*u,39*u,47.4*u),1.6*u,fill=ink); d.rounded_rectangle((29.6*u,38*u,34.4*u,52*u),1.6*u,fill=ink)
    for x,y in((68,38.4),(68,51.6),(61.4,45),(74.6,45)): d.ellipse(((x-2.7)*u,(y-2.7)*u,(x+2.7)*u,(y+2.7)*u),fill=ink)
    d.rounded_rectangle((44*u,35*u,56*u,42*u),2*u,fill=ink)
    for x in(40,60): d.ellipse(((x-4.6)*u,51.4*u,(x+4.6)*u,60.6*u),fill=ink)
    return im.resize((z,z),Image.LANCZOS)
def put(im,z,x,y):
    p=paddle(z); sh=Image.new('RGBA',im.size); sh.paste((0,6,24,150),(x,y+z//22),p.split()[3]); im=Image.alpha_composite(im,sh.filter(ImageFilter.GaussianBlur(z/16))); im.alpha_composite(p,(x,y)); return im
F='C:/Windows/Fonts/segoeui'
c=put(back(600,900),380,110,210); d=ImageDraw.Draw(c)
d.text((300,690),'PlayStation 5',font=ImageFont.truetype(F+'b.ttf',62),anchor='mm',fill='white'); d.text((300,752),'игры с приставки',font=ImageFont.truetype(F+'.ttf',31),anchor='mm',fill=(205,220,245,255))
c.convert('RGB').save(here+'/cover.png',optimize=True)
put(back(1920,1080),560,1180,230).convert('RGB').save(here+'/hero.png',optimize=True)
b=back(1024,1024).resize((256,256),Image.LANCZOS); b=put(b,216,20,22); m=Image.new('L',(1024,1024)); ImageDraw.Draw(m).rounded_rectangle((0,0,1023,1023),230,fill=255); b.putalpha(m.resize((256,256),Image.LANCZOS))
b.save(here+'/play.ico',sizes=[(n,n) for n in(16,24,32,48,64,128,256)])
# play.res: значок в виде ресурсов Windows, дальше его превращает в icon.o windres
import struct
def res(kind,name,data,flags):
    h=struct.pack('<HHHH',0xffff,kind,0xffff,name)+struct.pack('<IHHII',0,flags,0x409,0,0)
    return struct.pack('<II',len(data),len(h)+8)+h+data+b'\0'*(-len(data)%4)
ico=open(here+'/play.ico','rb').read(); n=struct.unpack('<H',ico[4:6])[0]
out=struct.pack('<IIHHHHIHHII',0,32,0xffff,0,0xffff,0,0,0,0,0,0); group=struct.pack('<HHH',0,1,n)
for i in range(n):
    e=ico[6+16*i:22+16*i]; size,off=struct.unpack('<II',e[8:]); out+=res(3,i+1,ico[off:off+size],0x1010); group+=e[:12]+struct.pack('<H',i+1)
open(here+'/play.res','wb').write(out+res(14,1,group,0x1030))
