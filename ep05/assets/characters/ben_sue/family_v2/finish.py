from pathlib import Path
import json,re,ast,hashlib
from build import build,PARAMS,EXPRS,POSES
HERE=Path(__file__).resolve().parent
def compact(source):
    # Neutral geometry untouched. Recompute distance skinning against main control bones.
    out=[]
    mapping={}
    for line in source.splitlines():
        if line.startswith('bone(') and '_b_bind_' in line:
            name=re.search(r'name="([^"]+)"',line).group(1)
            parent=re.search(r'parent="([^"]+)"',line).group(1)
            mapping[name]=parent
    for line in source.splitlines():
        if line.startswith('bone(') and '_b_bind_' in line:continue
        if line.startswith('skin('):
            m=re.search(r'bones=(\[.*?\])',line)
            bones=ast.literal_eval(m.group(1));bones=list(dict.fromkeys(mapping.get(b,b) for b in bones))
            line=line[:m.start(1)]+json.dumps(bones)+line[m.end(1):]
            if len(bones)==1:line=re.sub(r'max_influences=\d+','max_influences=1',line)
        out.append(line)
    return '\n'.join(out)+'\n'
def lightweight(source):
    """Hand-authored distant-shot LOD. Preserve separate hands, rig, materials,
    expression pieces and silhouette-defining accessory meshes."""
    out=[]
    for line in source.splitlines():
        if ' = loft(' in line and re.search(r'_m_(portrait|torso|arm_[lr]|leg_[lr]|boot_[lr]|scalp_cap) = loft',line):
            end=line.index(') |')
            start=line.index(' = loft(')+8
            sections=ast.literal_eval(line[start:end])
            reduced=[]
            for i,(z,ring) in enumerate(sections):
                if i not in (0,len(sections)-1) and i%2:continue
                reduced.append((z,ring[::2]))
            line=line[:start]+str(reduced).replace(' ','')+line[end:]
        if ' = sphere(' in line and re.search(r'_m_(?:.*rivet|freckle|web|.*knuckle).* =',line):
            line=re.sub(r'segs=20(?=\))','segs=12',line)
            line=re.sub(r'segs=12(?=\))','segs=10',line)
        out.append(line)
    return '\n'.join(out)+'\n'

if __name__=='__main__':
    for kind,p in PARAMS.items():
        d=HERE/kind; src=(d/(kind+'.sculta')).read_text(); (d/(kind+'_compact.sculta')).write_text(compact(src))
        (d/(kind+'_light.sculta')).write_text(compact(lightweight(src)))
        (d/'character.py').write_text(f'''"""Standalone authoring API, from shared editable worker package."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent.parent))
from build import build as _build,POSES,EXPRS
from finish import compact,lightweight
PREFIX={p['prefix']!r}
TEXTURES=[]  # Native procedural material definitions, no external image dependencies.
def build(controls=None):
    controls=controls or {{}}
    result=_build({kind!r},controls)
    if controls.get('lightweight'):return compact(lightweight(result))
    return compact(result) if controls.get('compact') else result
''')
        ev=json.loads((d/'eval.json').read_text())
        parts=ev['parts'];mn=[min(v['bbox_min'][j] for v in parts.values()) for j in range(3)];mx=[max(v['bbox_max'][j] for v in parts.values()) for j in range(3)]
        bones={}
        for line in src.splitlines():
            if line.startswith('bone('):
                call=ast.parse(line).body[0].value
                kw={k.arg:ast.literal_eval(k.value) for k in call.keywords};bones[kw['name']]=kw
        anchors={}
        for side in ('l','r'):
            s=1 if side=='r' else -1;name=f"{p['prefix']}_b_hand_{side}"
            at=bones[name]['at'];anchor=[s*.003*p['height']/1.68,-.011*p['height']/1.68,-.07*p['height']/1.68]
            anchors[side]={'bone':name,'rest_world_xyz':list(at),'rest_world_grip_offset':anchor,'rest_world_grip_xyz':[x+y for x,y in zip(at,anchor)],'note':'authored approximate grip center, transforms with hand; rigid contact not validated'}
        (d/'manifest.json').write_text(json.dumps(dict(identity=kind,prefix=p['prefix'],units='metres',front='-Y',up='+Z',mesh_parts=len(parts),tris=sum(v['tris'] for v in parts.values()),native_strict_ok=ev['ok'],strict_elapsed_ms=ev['elapsed_ms'],bbox_min=mn,bbox_max=mx,bones=len(bones),compact_bones=sum('_b_bind_' not in b for b in bones),finger_controls=sum(any(f'_b_{f}' in b for f in ('index','middle','ring','little','thumb')) for b in bones),anchors=anchors,textures=[],source_sha256=hashlib.sha256(src.encode()).hexdigest()),indent=2))
