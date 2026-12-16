import sys
NOTE={(2,0),(3,0),(2,1),(4,1),(2,2),(2,3),(0,3),(1,3),(0,4),(1,4)}
# (col,row); the flag's tip (4,1) is the tile that has come loose from the mosaic
def build(rounded=True):
    pad,gap,n=150,26,5
    size=(1024-2*pad-(n-1)*gap)/n
    tiles_dim=[];tiles_note=[]
    for r in range(n):
        for c in range(n):
            x=pad+c*(size+gap);y=pad+r*(size+gap)
            if (c,r) in NOTE: tiles_note.append((c,r,x,y))
            else: tiles_dim.append((c,r,x,y))
    rx=34
    BIG=60
    ROUND={(0,3):(BIG,rx,rx,rx),(0,4):(rx,rx,rx,BIG),(1,4):(rx,rx,BIG,rx)}  # top-left, top-right, bottom-right, bottom-left: rounds the note head
    def rect(c,r,x,y,cls,extra=''):
        a,b,d,e=ROUND.get((c,r),(rx,rx,rx,rx)) if (c,r) in NOTE else (rx,rx,rx,rx)
        # tl, tr, br, bl
        if (c,r)==(0,4): a,b,d,e=rx,rx,rx,BIG
        if (c,r)==(1,4): a,b,d,e=rx,rx,BIG,rx
        if (c,r)==(0,3): a,b,d,e=BIG,rx,rx,rx
        w=size
        path=(f"M {x+a:.2f},{y:.2f} H {x+w-b:.2f} A {b},{b} 0 0 1 {x+w:.2f},{y+b:.2f} V {y+w-d:.2f} A {d},{d} 0 0 1 {x+w-d:.2f},{y+w:.2f} "
              f"H {x+e:.2f} A {e},{e} 0 0 1 {x:.2f},{y+w-e:.2f} V {y+a:.2f} A {a},{a} 0 0 1 {x+a:.2f},{y:.2f} Z")
        return f'<path id="tile-{c}-{r}" d="{path}" {cls}{extra}/>'
    dim='\n      '.join(rect(c,r,x,y,'style="fill:#ffffff;fill-opacity:0.055;stroke:#ffffff;stroke-opacity:0.08;stroke-width:3"') for c,r,x,y in tiles_dim)
    note=[]
    for c,r,x,y in tiles_note:
        extra=''
        if (c,r)==(4,1):
            cx,cy=x+size/2,y+size/2
            extra=f' transform="rotate(11 {cx:.2f} {cy:.2f}) translate(14 -10)"'
        note.append(rect(c,r,x,y,'style="fill:url(#noteFill);stroke:#ffffff;stroke-opacity:0.9;stroke-width:3"',extra))
    note='\n      '.join(note)
    bg_rx=224 if rounded else 0
    return f'''<?xml version="1.0" encoding="UTF-8" standalone="no"?>
<svg
   xmlns="http://www.w3.org/2000/svg"
   xmlns:svg="http://www.w3.org/2000/svg"
   xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape"
   xmlns:sodipodi="http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd"
   xmlns:xlink="http://www.w3.org/1999/xlink"
   width="1024" height="1024" viewBox="0 0 1024 1024" version="1.1" id="svg-tessera-icon"
   inkscape:version="1.3 (0e150ed, 2023-07-21)" sodipodi:docname="tessera-icon.svg">
  <title id="title1">Tessera</title>
  <desc id="desc1">An eighth note built from rounded mosaic tiles on a black background. One tile has come loose from the mosaic.</desc>
  <sodipodi:namedview id="namedview1" pagecolor="#ffffff" bordercolor="#666666" borderopacity="1.0"
     inkscape:showpageshadow="2" inkscape:pageopacity="0.0" inkscape:pagecheckerboard="0" inkscape:deskcolor="#d1d1d1"
     inkscape:document-units="px" inkscape:zoom="0.7" inkscape:cx="512" inkscape:cy="512"
     inkscape:window-width="1440" inkscape:window-height="900" inkscape:window-x="0" inkscape:window-y="0"
     inkscape:window-maximized="1" inkscape:current-layer="layer-tiles" showgrid="false"/>
  <defs id="defs1">
    <linearGradient id="bgFill" x1="140" y1="0" x2="884" y2="1024" gradientUnits="userSpaceOnUse" inkscape:collect="always">
      <stop offset="0" style="stop-color:#242424;stop-opacity:1" id="bg-stop-0"/>
      <stop offset="1" style="stop-color:#060606;stop-opacity:1" id="bg-stop-1"/>
    </linearGradient>
    <linearGradient id="noteFill" x1="150" y1="874" x2="874" y2="150" gradientUnits="userSpaceOnUse" inkscape:collect="always">
      <stop offset="0" style="stop-color:#ffffff;stop-opacity:1" id="note-stop-0"/>
      <stop offset="0.55" style="stop-color:#ececec;stop-opacity:1" id="note-stop-1"/>
      <stop offset="1" style="stop-color:#c4c4c4;stop-opacity:1" id="note-stop-2"/>
    </linearGradient>
    <radialGradient id="glow" cx="330" cy="760" r="520" gradientUnits="userSpaceOnUse" inkscape:collect="always">
      <stop offset="0" style="stop-color:#ffffff;stop-opacity:0.10" id="glow-stop-0"/>
      <stop offset="1" style="stop-color:#ffffff;stop-opacity:0" id="glow-stop-1"/>
    </radialGradient>
  </defs>
  <g inkscape:groupmode="layer" id="layer-background" inkscape:label="Background">
    <rect id="background" x="0" y="0" width="1024" height="1024" rx="{bg_rx}" ry="{bg_rx}" style="fill:url(#bgFill);stroke:none"/>
    <rect id="glow-wash" x="0" y="0" width="1024" height="1024" rx="{bg_rx}" ry="{bg_rx}" style="fill:url(#glow);stroke:none"/>
  </g>
  <g inkscape:groupmode="layer" id="layer-mosaic" inkscape:label="Mosaic (empty tiles)">
      {dim}
  </g>
  <g inkscape:groupmode="layer" id="layer-tiles" inkscape:label="Note (lit tiles)">
      {note}
  </g>
</svg>
'''
import os
os.chdir(os.path.dirname(os.path.abspath(__file__)) or '.')
open('tessera-icon.svg','w').write(build(True))
open('tessera-icon-fullbleed.svg','w').write(build(False))
