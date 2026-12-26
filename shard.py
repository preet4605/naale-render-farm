"""shard.py <index> <total> <start> <end> : render every <total>-th 24-frame segment of the range into out/."""
import os,pathlib,subprocess,sys,time
import cv2,numpy as np
H=pathlib.Path(__file__).resolve().parent;sys.path.insert(0,str(H));import captions
FF=os.environ.get('FFMPEG','ffmpeg');W,HH,SEG,N=720,1280,24,1642
i,n,s,e=map(int,sys.argv[1:5]);e=min(e,N);O=H/'out';O.mkdir(exist_ok=True);B=H/'target/release/naale'
for a in list(range(s//SEG*SEG,e,SEG))[i::n]:
    z=min(a+SEG,N);t0=time.time();part=O/f'{a:04d}.part.mp4'
    p=subprocess.Popen([str(B),str(a),str(z),str(W),str(HH),'1'],stdout=subprocess.PIPE,cwd=H)
    x=subprocess.Popen([FF,'-y','-v','error','-f','rawvideo','-pix_fmt','rgb24','-s','1080x1920','-r','24','-i','-','-vf','scale=out_color_matrix=bt709:out_range=tv','-c:v','libx264','-preset','medium','-crf','19','-maxrate','14M','-bufsize','28M','-pix_fmt','yuv420p','-colorspace','bt709','-color_primaries','bt709','-color_trc','bt709','-video_track_timescale','12288',str(part)],stdin=subprocess.PIPE)
    for f in range(a,z):
        b=p.stdout.read(W*HH*3)
        if len(b)!=W*HH*3: raise SystemExit(f'renderer stopped at frame {f}')
        im=cv2.resize(np.frombuffer(b,'u1').reshape(HH,W,3),(1080,1920),interpolation=cv2.INTER_LANCZOS4)
        im=cv2.addWeighted(im,1.35,cv2.GaussianBlur(im,(0,0),1.6),-.35,0)
        x.stdin.write(captions.draw(im.copy(),f).tobytes())
    x.stdin.close()
    if x.wait() or p.wait(): raise SystemExit(f'segment {a} failed')
    part.rename(O/f'{a:04d}.mp4');print(f'segment {a}-{z-1}: {(time.time()-t0)/(z-a):.2f} s/frame',flush=True)
