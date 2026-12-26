"""shard.py <index> <total> <start> <end> : render this worker's evenly weighted share of 24-frame segments into out/."""
import os,pathlib,subprocess,sys,time
import cv2,numpy as np
H=pathlib.Path(__file__).resolve().parent;sys.path.insert(0,str(H));import captions
FF=os.environ.get('FFMPEG','ffmpeg');W,HH,SEG,N=720,1280,24,1800
# measured s/frame of each 24-frame segment (run 51899449629); used only to share work evenly
COST=[1.85,5.78,8.20,5.25,4.46,2.30,2.68,2.67,2.88,2.32,2.34,2.20,6.09,5.26,2.77,4.04,4.94,3.85,1.32,5.15,7.40,4.75,7.06,6.57,6.87,5.77,5.21,7.40,10.93,8.83,7.96,6.19,5.71,4.69,5.65,7.09,4.21,4.70,4.26,7.76,6.78,7.21,6.83,5.92,6.35,4.80,2.72,2.31,6.11,9.14,3.82,3.22,5.06,5.26,6.45,8.71,4.27,3.82,3.57,5.76,3.46,1.62,3.95,4.75,5.45,2.93,2.86,2.50,2.69,3.5,0.3,0.3,3.0,5.0,4.0]
def mine(i,n,s,e,only=()):
    load=[0.0]*n;out=[]
    for a in sorted([a for a in range(s//SEG*SEG,e,SEG) if not only or a in only],key=lambda a:-COST[a//SEG]):
        k=load.index(min(load));load[k]+=COST[a//SEG]
        if k==i: out.append(a)
    return out
if __name__=='__main__':
    i,n,s,e=map(int,sys.argv[1:5]);e=min(e,N);O=H/'out';O.mkdir(exist_ok=True);B=H/'target/release/naale'
    only=tuple(int(x) for x in sys.argv[5].split(',')) if len(sys.argv)>5 and sys.argv[5] else ()
    for a in mine(i,n,s,e,only):
        z=min(a+SEG,N);t0=time.time();part=O/f'{a:04d}.part.mp4'
        p=subprocess.Popen([str(B),str(a),str(z),str(W),str(HH),'1'],stdout=subprocess.PIPE,cwd=H)
        x=subprocess.Popen([FF,'-y','-v','error','-f','rawvideo','-pix_fmt','rgb24','-s','1080x1920','-r','24','-i','-','-vf','scale=out_color_matrix=bt709:out_range=tv','-c:v','libx264','-preset','medium','-crf','19','-maxrate','11M','-bufsize','11M','-pix_fmt','yuv420p','-colorspace','bt709','-color_primaries','bt709','-color_trc','bt709','-video_track_timescale','12288',str(part)],stdin=subprocess.PIPE)
        for f in range(a,z):
            b=p.stdout.read(W*HH*3)
            if len(b)!=W*HH*3: raise SystemExit(f'renderer stopped at frame {f}')
            im=cv2.resize(np.frombuffer(b,'u1').reshape(HH,W,3),(1080,1920),interpolation=cv2.INTER_LANCZOS4)
            im=cv2.addWeighted(im,1.35,cv2.GaussianBlur(im,(0,0),1.6),-.35,0)
            x.stdin.write(captions.draw(im.copy(),f).tobytes())
        x.stdin.close()
        if x.wait() or p.wait(): raise SystemExit(f'segment {a} failed')
        part.rename(O/f'{a:04d}.mp4');print(f'segment {a}-{z-1}: {(time.time()-t0)/(z-a):.2f} s/frame',flush=True)
