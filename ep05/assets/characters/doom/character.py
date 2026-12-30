"""Episode 5 film character module for God Emperor Doom.

Controls (0..1 unless noted; shared pipeline clamps controls to >= 0):
  heart      : 0.0..1.5 (default 1.0) — green chest heart glow multiplier.
  cracked    : 0/1 (default 0) — fractured right-hand dorsal gauntlet plate.
  shard      : 0/1 (default 0) — red glass splinter embedded in the index-side crack seam.
  eyes_glow  : 0..1 (default 0) — green eye + dimmed eye-rim emission.
  fist_r     : 0..1 (default 0) — right-hand sequential fist curl (little, ring, middle, index; thumb wraps across index/middle).
  reach_r    : 0..1 (default 0) — right-hand open/reach finger extension.
  thumb_r    : 0..1 (default 0) — when shard=1 with half-closed hand: 0 = away, 0.5 = just beside the shard, 1 = covers the shard completely.
  cape       : 0/1 (default 1) — royal mantle cape visibility.
"""
from __future__ import annotations

from functools import lru_cache
from pathlib import Path

HERE = Path(__file__).resolve().parent

PREFIX = "gd"

TEXTURES = [
    HERE / "doom_mask_v5_color.png",
    HERE / "doom_mask_v5_normal.png",
    HERE / "doom_mask_v5_orm.png",
    HERE / "doom_iron_v5_1k_color.png",
    HERE / "doom_iron_v5_1k_normal.png",
    HERE / "doom_iron_v5_1k_orm.png",
    HERE / "doom_hood_v5_albedo.png",
    HERE / "doom_hood_v5_flat.png",
    HERE / "doom_weave.png",
    HERE / "doom_weave_nrm.png",
    HERE / "doom_royal_cape_albedo.png",
    HERE / "doom_royal_cape_normal.png",
    HERE / "doom_royal_cape_seated_albedo.png",
    HERE / "doom_royal_cape_seated_normal.png",
]

# Mesh files loaded via load_solid() — staged into work_dir by ep05/pipeline/characters.py
STAGE_FILES = [
    HERE / "doom_sculpt_mask_K3.glb",
    HERE / "doom_royal_cape.glb",
]

# Bone comparison with beneath-battleworld/ep05/clips/kang_*.json:
# All 37 clip bones exist verbatim in Doom's rig:
#   chest, foot_l, foot_r, forearm_l, forearm_r, hand_l, hand_r, head,
#   index2_l, index2_r, index_l, index_r, little2_l, little2_r, little_l, little_r,
#   middle2_l, middle2_r, middle_l, middle_r, neck, pelvis,
#   ring2_l, ring2_r, ring_l, ring_r, shin_l, shin_r, spine,
#   thigh_l, thigh_r, thumb2_l, thumb2_r, thumb_l, thumb_r,
#   upperarm_l, upperarm_r
# Doom-only extra bones (not in kang_*.json clips):
#   cape_top, cape_mid, cape_lower, eye_l, eye_r, bind_*
BONE_MAP: dict[str, str] = {}

import math
import re

for _variant in (0, 1):
    _shell = f"gd_shell{_variant}"
    STAGE_FILES.append(HERE / (_shell + ".glb"))
    TEXTURES.extend([HERE / (_shell + ".png"), HERE / (_shell + "_orm.png")])

_OLD_HAND = re.compile(r'^(?:skin\(part=")?gd_m_(?:palm_(?:cuff|spine\d)|(?:index|middle|ring|little|thumb)\w*)_r[ "]+')

def _hand(fist, reach, thumb, cracked, shard):
    """Pose in millimetres in the hand bind frame. All pieces follow the wrist."""
    shell = f"gd_shell{int(bool(cracked or shard))}"
    out = [f'mat_def("gd_a_shell",color=(.86,.86,.86),metallic=1,roughness=1,base_color_tex="{shell}.png",orm_tex="{shell}_orm.png")']
    def add(name, shape, material="iron_brush"):
        name = 'gd_m_gauntlet_' + name
        out.extend([f'{name} = {shape} | mat("gd_a_{material}")',
                    f'skin(part="{name}",bones=["gd_b_hand_r"],max_influences=1,method="distance",skinning="dqs")'])

    def vec(p):
        return '(' + ','.join(f'{q*.001:.7f}' for q in p) + ')'

    def joint(name, p, r, mat='rubber'):
        add(name,f'sphere({r*.001:.7f},segs=20) | move{vec(p)} | smooth(angle=72)',mat)

    def link(name, a, b, r, facing=0):
        delta=[q-p for p,q in zip(a,b)]
        length=math.dist(a,b)
        pitch=math.degrees(math.acos(-delta[2]/length))
        yaw=math.degrees(math.atan2(-delta[1],-delta[0])) if pitch else 0
        transform=f' | rot(0,0,{facing:.5f}) | rot(0,{pitch:.5f},0) | rot(0,0,{yaw:.5f}) | move{vec(a)}'
        add(name,f'tube([{vec(a)},{vec(b)}],r={r*.001:.6f},segs=20) | smooth(angle=70)','rubber')
        # Scalloped metal sleeve, with a narrow polished band at the distal edge.
        for tag,levels,mat in [('shell',[(.89,.73),(.81,1),(.32,1.06),(.15,.87)],'iron_brush'),
                               ('hem',[(.82,.99),(.78,1.025),(.75,1.02)],'bevel')]:
            rings=[]
            for t,s in levels:
                ring=[]
                for i in range(20):
                    a0=i*math.pi/10
                    ring.append(vec((r*(.39+.88*s*math.cos(a0)),r*s*math.sin(a0))))
                rings.append(f'({-length*t*.001:.7f},['+','.join(ring)+'])')
            add(name+tag,'loft(['+','.join(rings)+']) | smooth(angle=55)'+transform,mat)

    add('plate',f'load_solid("{shell}.glb",yup=false) | smooth(angle=42)','shell')
    if shard:
        # 558: side seam at index edge of dorsal crack. Thin 9x2 mm faceted red glass sliver, ~1/3 showing.
        out.append('mat_def("gd_a_splinter",color=(.54,.010,.016),metallic=.06,roughness=.05,emissive=(.92,.020,.010),emissive_strength=.24)')
        add('splinter',
            'loft(['
            '(0.7990,[(.3824,-.0796),(.3827,-.0799),(.3829,-.0797)]),'
            '(0.8004,[(.3818,-.0845),(.3853,-.0832),(.3840,-.0804)]),'
            '(0.8016,[(.3816,-.0880),(.3851,-.0858),(.3832,-.0826)]),'
            '(0.8024,[(.3820,-.0892),(.3836,-.0882),(.3824,-.0874)])'
            ']) | smooth(angle=1)',
            'splinter')

    finger_specs = [
        (-82.0, 84.0, 9.7, (80.0, 171.0, 240.0)),
        (-60.5, 90.0, 10.0, (78.0, 170.0, 236.0)),
        (-39.0, 84.0, 9.5, (78.0, 170.0, 232.0)),
        (-18.0, 71.0, 8.5, (75.0, 168.0, 224.0)),
    ]
    for i,(y,length,r,angles) in enumerate(finger_specs):
        label=f'd{i}'
        delay=(3-i)*.105
        t=_clamp((fist-delay)/.685,0,1)
        t=t*t*(3-2*t)
        p=(359.0,y,774.0+(3.0 if i==3 else 0.0))
        joint(label+'root',p,r+.5)
        joint(label+'seat',(377.4,y,778.5),r*.92,'groove')
        joint(label+'cap',(379.0,y,778.5),r*.86,'iron_brush')
        for j,(portion,angle) in enumerate(zip((.49,.29,.22),angles)):
            theta=math.radians(angle*t+(1-t)*(3+6*j+reach*6))
            q=(p[0]-length*portion*math.sin(theta),y,p[2]-length*portion*math.cos(theta))
            radius=r*(1-.087*j)
            link(label+str(j),p,q,radius)
            joint(label+'j'+str(j),q,radius)
            p=q

    def mix(a,b,t):
        return tuple(x+(y-x)*t for x,y in zip(a,b))
    # Oppose at the base first, flex the last joint onto the curled fingers last.
    a=(346.0,-76.0,842.0)
    mid=(329.0,-108.0,810.0)
    tip=(319.0,-114.0,773.0)
    if shard:
        tu = 2.0 * thumb - 1.0
        mid=mix((335.0,-114.0,812.0),(358.0,-115.0,814.0),.5+.5*tu)
        tip=mix((331.0,-121.0,778.0),(374.0,-104.0,796.0),tu+1.0) if tu<0 else mix((374.0,-104.0,796.0),(394.0,-89.0,801.0),tu)
    close=_clamp((fist-(.55 if shard else .15))/(.45 if shard else .85),0,1)
    close=close*close*(3-2*close)
    mid=mix(mid,(299.0,-96.0,798.0),close)
    tip=mix(tip,(291.0,-55.0,778.0),close)
    thumb_facing = 90.0 * (1.0 - close) + (-75.0) * close
    joint('base',a,13.0)
    link('thenar',a,mid,12.0,thumb_facing)
    joint('hinge',mid,11.7)
    link('thumb',mid,tip,10.6,thumb_facing)
    joint('pad',tip,10.6)
    return out


@lru_cache(maxsize=1)
def _base_text() -> str:
    text = (HERE / "god_emperor_doom_ep05.sculta").read_text(encoding="utf-8")
    # Sculta pays for a texture once per part: the 2048 iron on ~100 parts cost 40 s a frame, 1024 costs 3 s.
    return text.replace("doom_iron_v5_", "doom_iron_v5_1k_")


def _clamp(val: float, lo: float, hi: float) -> float:
    return max(lo, min(hi, float(val)))


def build(controls: dict | None = None) -> str:
    c = controls or {}
    heart = _clamp(c.get("heart", 1.0), 0.0, 1.5)
    cracked = 1 if float(c.get("cracked", 0)) >= 0.5 else 0
    eyes_glow = _clamp(c.get("eyes_glow", 0.0), 0.0, 1.0)
    fist_r = _clamp(c.get("fist_r", 0.0), 0.0, 1.0)
    reach_r = _clamp(c.get("reach_r", 0.0), 0.0, 1.0)
    thumb_r = _clamp(c.get("thumb_r", 0.0), 0.0, 1.0)
    shard = 1 if float(c.get("shard", 0)) >= 0.5 else 0
    cape = 1 if float(c.get("cape", 1)) >= 0.5 else 0

    lines: list[str] = []
    for line in _base_text().splitlines():
        if _OLD_HAND.match(line):
            continue
        if line.startswith("heart_pulse ="):
            lines.append(f"heart_pulse = {heart:.4f}")
            continue
        if not cape and (
            line.startswith("gd_m_mantle_cape_continuous =")
            or 'part="gd_m_mantle_cape_continuous"' in line
        ):
            continue
        if line.startswith('mat_def("gd_a_cloth",'):
            lines.append(line.replace('base_color_tex="doom_hood_v5_albedo.png"', 'base_color_tex="doom_hood_v5_flat.png"'))
            continue
        if (
            line.startswith("gd_m_hood_outer_")
            or line.startswith("gd_m_collar_gather_")
            or line.startswith("gd_m_neck_tailored_undercowl")
            or line.startswith("gd_m_royal_pelvic_tabard")
        ):
            line = line.replace("smooth(angle=70)", "smooth(angle=120)").replace("smooth(angle=71)", "smooth(angle=120)")
        if eyes_glow > 0.0:
            if line.startswith('mat_def("gd_a_sclera",'):
                e = 0.16 * eyes_glow
                lines.append(
                    f'mat_def("gd_a_sclera",color=(0.008,0.012,0.010),roughness=0.55,metallic=0,'
                    f'emissive=(0.01,0.16,0.04),emissive_strength={e:.4f})'
                )
                continue
            if line.startswith('mat_def("gd_a_iris",'):
                e = 1.35 * eyes_glow
                lines.append(
                    f'mat_def("gd_a_iris",color=(0.04,0.22,0.08),roughness=0.22,metallic=0.02,'
                    f'emissive=(0.06,0.78,0.22),emissive_strength={e:.4f})'
                )
                continue
            if line.startswith('mat_def("gd_a_pupil",'):
                e = 5.5 * eyes_glow
                lines.append(
                    f'mat_def("gd_a_pupil",color=(0.45,0.95,0.58),roughness=0.14,metallic=0.0,'
                    f'emissive=(0.55,1.0,0.68),emissive_strength={e:.4f})'
                )
                lines.append(
                    f'mat_def("gd_a_eye_rim",color=(0.14,0.22,0.16),roughness=0.62,metallic=0.55,'
                    f'emissive=(0.08,0.65,0.20),emissive_strength={0.05 * eyes_glow:.4f})'
                )
                continue
            if line.startswith("gd_m_mask_eye_chamfer_"):
                lines.append(line.replace('mat("gd_a_mask_edge")', 'mat("gd_a_eye_rim")'))
                continue
        lines.append(line)

    lines.extend(_hand(fist_r, reach_r, thumb_r, cracked, shard))
    return "\n".join(lines) + "\n"
