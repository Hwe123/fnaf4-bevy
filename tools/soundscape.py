"""Generate our dry stereo room loop and separate pulse stem with numpy + ffmpeg."""
from pathlib import Path
import numpy as np
import subprocess
root=Path(__file__).resolve().parents[1]/'src'
rate=32000
def export(name,pcm):
    subprocess.run(['ffmpeg','-loglevel','error','-y','-f','f32le','-ar',str(rate),'-ac','2','-i','-','-c:a','libvorbis','-q:a','5',str(root/name)],input=pcm.astype('<f4').tobytes(),check=True)
tau=2*np.pi
t=np.arange(rate*48)/rate
room=np.zeros((len(t),2))
for ch in (0,1):
    phase=ch*.61
    swell=.6+.25*np.sin(tau*t/16+phase)+.15*np.cos(tau*t/6)
    tone=np.sin(tau*54*t+phase)+.47*np.sin(tau*54.5*t+phase)+.34*np.cos(tau*109*t+2*phase)
    room[:,ch]=swell*tone*.105
    room[:,ch]+=.018*np.sin(tau*218.25*t+.86*np.sin(tau*t/8+phase))*swell
# Slow wood strain, deliberately unlike footfalls and the breathing cue.
for i,(at,duration,pan,pitch) in enumerate([(8.4,2.8,-.65,155),(20.8,1.8,.44,182),(33.15,3.4,.69,141),(43.1,1.6,-.5,176)]):
    u=np.arange(int(rate*duration))/rate
    env=np.sin(np.pi*u/duration)**2
    phase=tau*(pitch*u+4*u*u)+.45*np.sin(17*u)+.09*np.sin(57*u)
    creak=env*(np.sin(phase)+.37*np.sin(2.03*phase)+.22*np.sin(3.8*phase))*.115
    for delay,gain in [(0,1),(.083,.26),(.184,.15),(.315,.07)]:
        idx=int(rate*(at+delay))
        room[idx:idx+len(u)]+=creak[:,None]*np.array([1-pan,1+pan])*gain
room*=np.minimum(1,np.minimum(t,48-t)*2)[:,None]
export('room.ogg',room)
u=np.arange(rate)/rate
beat=np.zeros_like(u)
for delay,gain,f in [(.03,.65,69),(.23,.42,82)]:
    x=np.maximum(0,u-delay)
    beat+=gain*np.sin(tau*(f*x+2.1*(1-np.exp(-24*x))))*np.exp(-19*x)*(1-np.exp(-120*x))
export('pulse.ogg',np.column_stack([beat,beat]))
