# Converts stroked SVG icons into filled outlines GTK's symbolic renderer draws as intended.
import math, re, sys, xml.etree.ElementTree as ET
NS='{http://www.w3.org/2000/svg}'
def tokens(d):
    for m in re.finditer(r'[A-Za-z]|-?(?:\d+\.?\d*|\.\d+)(?:e-?\d+)?', d):
        yield m.group()
def parse(d):
    toks=list(tokens(d)); i=0; cmd=None; out=[]
    def num():
        nonlocal i; v=float(toks[i]); i+=1; return v
    while i<len(toks):
        if re.match('[A-Za-z]',toks[i]): cmd=toks[i]; i+=1
        n={'M':2,'L':2,'H':1,'V':1,'C':6,'S':4,'Q':4,'T':2,'A':7,'Z':0}[cmd.upper()]
        if n==0: out.append((cmd,[])); continue
        args=[num() for _ in range(n)]
        out.append((cmd,args))
        if cmd=='M': cmd='L'
        if cmd=='m': cmd='l'
    return out
def arc_pts(x1,y1,rx,ry,phi,fa,fs,x2,y2,steps=24):
    if rx==0 or ry==0: return [(x2,y2)]
    phi=math.radians(phi); c,s=math.cos(phi),math.sin(phi)
    dx,dy=(x1-x2)/2,(y1-y2)/2; x1p=c*dx+s*dy; y1p=-s*dx+c*dy
    rx,ry=abs(rx),abs(ry); lam=x1p**2/rx**2+y1p**2/ry**2
    if lam>1: rx*=math.sqrt(lam); ry*=math.sqrt(lam)
    num=rx*rx*ry*ry-rx*rx*y1p*y1p-ry*ry*x1p*x1p; den=rx*rx*y1p*y1p+ry*ry*x1p*x1p
    co=math.sqrt(max(0,num/den)) if den else 0
    if fa==fs: co=-co
    cxp=co*rx*y1p/ry; cyp=-co*ry*x1p/rx
    cx=c*cxp-s*cyp+(x1+x2)/2; cy=s*cxp+c*cyp+(y1+y2)/2
    ang=lambda ux,uy,vx,vy: math.atan2(ux*vy-uy*vx, ux*vx+uy*vy)
    t1=ang(1,0,(x1p-cxp)/rx,(y1p-cyp)/ry); dt=ang((x1p-cxp)/rx,(y1p-cyp)/ry,(-x1p-cxp)/rx,(-y1p-cyp)/ry)
    if not fs and dt>0: dt-=2*math.pi
    if fs and dt<0: dt+=2*math.pi
    return [(cx+rx*math.cos(t1+dt*k/steps)*c-ry*math.sin(t1+dt*k/steps)*s, cy+rx*math.cos(t1+dt*k/steps)*s+ry*math.sin(t1+dt*k/steps)*c) for k in range(1,steps+1)]
def flatten(d):
    subs=[]; cur=[]; x=y=sx=sy=0; px=py=None; closed=False
    for cmd,a in parse(d):
        rel=cmd.islower(); C=cmd.upper()
        def P(ax,ay): return (x+ax,y+ay) if rel else (ax,ay)
        if C=='M':
            if cur: subs.append((cur,closed))
            x,y=P(*a); sx,sy=x,y; cur=[(x,y)]; closed=False; px=None
        elif C=='L': x,y=P(*a); cur.append((x,y)); px=None
        elif C=='H': x=(x+a[0]) if rel else a[0]; cur.append((x,y)); px=None
        elif C=='V': y=(y+a[0]) if rel else a[0]; cur.append((x,y)); px=None
        elif C in 'CS':
            if C=='C': c1=P(a[0],a[1]); c2=P(a[2],a[3]); e=P(a[4],a[5])
            else:
                c1=(2*x-px[0],2*y-px[1]) if px else (x,y); c2=P(a[0],a[1]); e=P(a[2],a[3])
            for k in range(1,13):
                t=k/12; mt=1-t
                cur.append((mt**3*x+3*mt*mt*t*c1[0]+3*mt*t*t*c2[0]+t**3*e[0], mt**3*y+3*mt*mt*t*c1[1]+3*mt*t*t*c2[1]+t**3*e[1]))
            px=c2; x,y=e
        elif C=='Q':
            c1=P(a[0],a[1]); e=P(a[2],a[3])
            for k in range(1,13):
                t=k/12; mt=1-t; cur.append((mt*mt*x+2*mt*t*c1[0]+t*t*e[0], mt*mt*y+2*mt*t*c1[1]+t*t*e[1]))
            x,y=e; px=None
        elif C=='A':
            e=P(a[5],a[6]); cur+=arc_pts(x,y,a[0],a[1],a[2],int(a[3]),int(a[4]),e[0],e[1]); x,y=e; px=None
        elif C=='Z':
            cur.append((sx,sy)); x,y=sx,sy; closed=True; subs.append((cur,True)); cur=[(x,y)]; closed=False; px=None
    if len(cur)>1: subs.append((cur,closed))
    return subs
def poly(pts):
    # clockwise in SVG's y-down coords = positive shoelace
    area=sum(pts[i][0]*pts[(i+1)%len(pts)][1]-pts[(i+1)%len(pts)][0]*pts[i][1] for i in range(len(pts)))
    if area<0: pts=pts[::-1]
    return 'M '+' L '.join(f'{p[0]:.3f} {p[1]:.3f}' for p in pts)+' Z'
def circ(cx,cy,r,n=16): return poly([(cx+r*math.cos(2*math.pi*k/n), cy+r*math.sin(2*math.pi*k/n)) for k in range(n)])
def stroke(subs,w):
    h=w/2; parts=[]
    for pts,_ in subs:
        pts=[p for i,p in enumerate(pts) if i==0 or math.dist(p,pts[i-1])>1e-6]
        if len(pts)==1: parts.append(circ(*pts[0],h)); continue
        for (x1,y1),(x2,y2) in zip(pts,pts[1:]):
            L=math.dist((x1,y1),(x2,y2)); nx,ny=-(y2-y1)/L*h,(x2-x1)/L*h
            parts.append(poly([(x1+nx,y1+ny),(x2+nx,y2+ny),(x2-nx,y2-ny),(x1-nx,y1-ny)]))
        for p in pts: parts.append(circ(*p,h))
    return parts
def fill(subs):
    return ['M '+' L '.join(f'{p[0]:.3f} {p[1]:.3f}' for p in pts)+' Z' for pts,_ in subs if len(pts)>2]
for src,dst in zip(sys.argv[1::2],sys.argv[2::2]):
    root=ET.parse(src).getroot(); size=root.get('viewBox')
    sw=float(root.get('stroke-width','1.6')); rootfill=root.get('fill','none')
    fills=[]; strokes=[]
    for el in root.iter(NS+'path'):
        d=el.get('d'); subs=flatten(d)
        f=el.get('fill',rootfill); s=el.get('stroke',root.get('stroke','none')); w=float(el.get('stroke-width',sw))
        if f!='none': fills+=fill(subs)
        if s!='none': strokes+=stroke(subs,w)
    out=f'<svg xmlns="http://www.w3.org/2000/svg" width="{root.get("width")}" height="{root.get("height")}" viewBox="{size}">\n'
    if fills: out+=f'  <path fill="#bebebe" fill-rule="evenodd" d="{" ".join(fills)}"/>\n'
    if strokes: out+=f'  <path fill="#bebebe" fill-rule="nonzero" d="{" ".join(strokes)}"/>\n'
    out+='</svg>\n'
    open(dst,'w').write(out)
