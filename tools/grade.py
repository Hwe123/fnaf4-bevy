"""Blender 5.3 background compositor. Run from the game directory."""
from pathlib import Path
import json
import sys
import bpy

root = Path(__file__).resolve().parents[1]
out = root / "enhanced"
out.mkdir(exist_ok=True)
scene = bpy.context.scene
bpy.context.preferences.filepaths.save_version = 0
for obj in list(scene.objects):
    if obj.type != "CAMERA":
        bpy.data.objects.remove(obj,do_unlink=True)
for area in bpy.context.screen.areas:
    if area.type == "VIEW_3D":
        area.type="NODE_EDITOR"
        area.ui_type="CompositorNodeTree"
scene.view_settings.view_transform = 'Standard'
scene.render.resolution_percentage = 100
scene.render.dither_intensity = 0
scene.render.image_settings.file_format = 'PNG'
scene.render.image_settings.color_mode = 'RGBA'
scene.render.image_settings.compression = 28
scene.render.film_transparent = True
scene.render.engine = 'CYCLES'
scene.cycles.samples = 1
scene.render.use_compositing = True
group = bpy.data.node_groups.new('Night | Character finish', 'CompositorNodeTree')
scene.compositing_node_group = group
group.interface.new_socket(name="Image", in_out="OUTPUT", socket_type="NodeSocketColor")
def node(kind, label, x, y=0):
    n = group.nodes.new(kind)
    n.location = x,y
    n.label = label
    n.width = 195
    return n
def mix(kind, label, a,b,strength,x,y):
    m=node('ShaderNodeMix', label,x,y)
    m.data_type='RGBA'
    m.blend_type=kind
    m.clamp_result=False
    m.inputs[0].default_value=strength
    link(a,m.inputs[6])
    link(b,m.inputs[7])
    return m.outputs[2]
link=group.links.new
src=node('CompositorNodeImage','Исходный кадр',-980)
gamma=node('ShaderNodeGamma','Детали в тенях',-730)
link(src.outputs[0],gamma.inputs[0])
base=gamma.outputs[0]
blur=node('CompositorNodeBlur','Мягкая основа',-485,-220)
blur.inputs['Type'].default_value='Gaussian'
blur.inputs['Size'].default_value=(4.,4.)
link(base,blur.inputs[0])
# Unsharp mask bounded by a fraction of the local signal to avoid dark halos.
lift=mix('ADD','Фактура',base,base,.21,-245,130)
sharp=mix('SUBTRACT','Локальный контраст',lift,blur.outputs[0],.21,0,130)
floor=mix('SUBTRACT','Защита чёрного',base,base,.10,-245,-260)
detail=mix('LIGHTEN','Ограничение ореолов',sharp,floor,1.,245,130)
alpha=node('CompositorNodeSetAlpha','Исходный силуэт',495,130)
alpha.inputs['Type'].default_value='Replace Alpha'
# Directional colour separation. Constrain the rim to the original silhouette.
def wash(label,a,kind,strength,x,y):
    n=node('ShaderNodeMix',label,x,y)
    n.data_type='RGBA'
    n.blend_type=kind
    n.inputs[0].default_value=strength
    link(a,n.inputs[6])
    return n
tint=wash('Оттенок костюма',detail,'MULTIPLY',.65,495,140)
peaks=wash('Блики металла',detail,'SUBTRACT',1.,495,-120)
peaks.clamp_result=True
peaks.inputs[7].default_value=(.23,.23,.23,1.)
halo=node('CompositorNodeBlur','Рассеяние бликов',735,-120)
halo.inputs['Type'].default_value='Gaussian'
halo.inputs['Size'].default_value=(11.,8.)
link(peaks.outputs[2],halo.inputs[0])
lit=mix('ADD','Свет на зубах и глазах',tint.outputs[2],halo.outputs[0],.47,970,140)
matte=node('CompositorNodeBlur','Мягкий край маски',490,-430)
matte.inputs['Size'].default_value=(7.,7.)
matte.inputs['Type'].default_value='Gaussian'
link(src.outputs[1],matte.inputs[0])
edge=node('ShaderNodeMath','Внутренняя кромка',740,-430)
edge.operation='SUBTRACT'
edge.use_clamp=True
link(src.outputs[1],edge.inputs[0])
link(matte.outputs[0],edge.inputs[1])
rim=wash('Холодный контровой свет',edge.outputs[0],'MULTIPLY',1.,975,-250)
rim.inputs[7].default_value=(.022,.071,.125,1.)
finish=mix('ADD','Отделение от фона',lit,rim.outputs[2],1.,1210,130)
alpha.location=(1460,130)
link(finish,alpha.inputs[0])
link(src.outputs[1],alpha.inputs[1])
output=node('NodeGroupOutput','Результат',1700,130)
link(alpha.outputs[0],output.inputs[0])
def process(name, gamma_value):
    img=bpy.data.images.load(str(root/'game'/name))
    src.image=img
    palette=[(1.26,1.04,.90),(.86,1.08,1.38),(1.19,1.12,.86),(1.31,.94,.89),
             (1.25,1.09,.84),(1.28,.89,1.18),(.92,1.08,1.32),(.98,1.19,.87)]
    code=int(name.strip('M').split('.')[0])
    if name.startswith('M'):
        tone={3:6,4:0,5:2,10:3,11:1}[code]
    else:
        idx=next((i for i,c in enumerate(clips[:11]) if code in c),0)
        tone=[0,1,2,3,4,5,6,7,1,0,7][idx]
    color=palette[tone] if name not in ("M0011.png","M0005.png") else (1.05,1.09,1.04)
    tint.inputs[7].default_value=(*color,1.)
    gamma.inputs['Gamma'].default_value=gamma_value
    scene.render.resolution_x,scene.render.resolution_y=img.size
    scene.render.filepath=str(out/name)
    bpy.ops.render.render(write_still=True)
    if name=='0517.png':
        img.filepath='//../game/0517.png'
        scene.render.filepath="//../enhanced/0517.png"
        bpy.ops.wm.save_as_mainfile(filepath=str(root/'tools'/'Night.blend'),relative_remap=False)
    src.image=None
    bpy.data.images.remove(img)
clips=json.loads((root/'src/clips.json').read_text())
targets={f'M{sheet:04}.png':.865 for sheet in (3,4,5,10,11)}
for i,clip in enumerate(clips[:11]):
    for id in clip:
        targets[f'{id:04}.png']=.885 if i==6 else .918
for id in [381,378,387,379,380,397,392,401,395,396,386,383,388,384,385,423,398,451,402,419]:
    targets[f'{id:04}.png']=.94
for id in [5,263,264,265,266,267,286,288,290,304,313,805,806,807,*clips[16],*clips[29],*clips[30]]:
    targets[f"{id:04}.png"]=.94
for name,value in targets.items():
    if '--sample' in sys.argv and name not in ('0517.png','M0004.png','1186.png'):continue
    process(name,value)
