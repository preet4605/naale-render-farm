"""Shared rebel garment construction in the body's design coordinates."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'cassie'))
from build_suit import join,light
from build_head import hairstyle,light as closeup
from human_head import build_head,num,curve
from human_body import build_body,SIDES,tailoring
from math import sin,cos,pi

def wardrobe(palette,dust):
    return {n:f'color={rgb},roughness={rough},noise_scale=420,noise_color=0.16,weathering={dust},weather_color=(0.42,0.36,0.30),weather_roughness={rough},weather_scale=33'
            for n,(rgb,rough) in palette.items()}

def skirt(b,long):
    bones='pelvis thigh_l thigh_r'
    def hem(z,a,d=0):
        w,h=curve([(460,214,104),(650,197,115),(810,184,116),(910,174,113),(988,157,103)],z)
        return (w+d)*sin(a),-(h+d)*cos(a)*(1+.46*sin(a)**2),z
    b.surfaces['skirt']=(hem,bones)
    panel,strip,_=tailoring(b)
    for j in range(2):
        for s,h in SIDES:
            n='flap'+str(j)+h
            def angle(u): return pi*j+s*u
            z=465 if long else 646
            rows=[(z,.13,1.32),(810,.044,1.52),(978,.003,1.57)]
            panel(n,'skirt',[(v,angle(a),angle(c)) for v,a,c in rows],
                  'hide' if long else 'fabric',3,4,22)
            for i in (1,2):
                strip(n+str(i),'skirt',[(angle(row[i]),row[0]) for row in rows],1.6,5,'edge')

def clothed(params):
    lines=build_body(params).splitlines()
    for i,line in enumerate(lines):
        if ' = ' not in line: continue
        part=line.split('_m_')[1].split('_')[0]
        if part=='boot': lines[i]=line.replace('_a_armor','_a_hide')
        if part=='leg': lines[i]=line.replace('_a_fabric','_a_trousers')
    return '\n'.join(lines)+'\n'

def previews(here,name,prefix,asset,head,focus,fov):
    (here/(name+'.sculta')).write_text(asset)
    (here/'preview_body.sculta').write_text(f'include "{name}.sculta"\n'+light.replace('cs_',prefix+'_')+
        'camera(eye=(0,-4.22,1.02),target=(0,0,0.91),fov=27)\n')
    (here/'preview_face.sculta').write_text(head+closeup.replace('cs_',prefix+'_')+
        f'camera(eye=(0,-0.77,{focus}),target=(0,0,{focus}),fov={fov})\n')
