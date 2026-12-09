#ifdef V17
 { /* ---- v17 "Lumen" grade: runs on the display-referred colour, after the v6 filmic shoulder / saturation / contrast ---- */
   vec4 s0=texture2D(uScene,uv);
   bool tiled=(uTile.z<0.999||uTile.w<0.999);                                  /* F9 photo mode renders tiles: neighbourhood taps would seam, so only per-pixel steps run there */
   if(!tiled){
     /* (1) bilateral local contrast ("clarity"): 12 golden-angle taps, luminance-ratio domain -> hue preserving, no halos on hard edges */
     float lc=luma(s0.rgb)+0.02; float rad=V17_RADIUS*max(uSS,1.0); float acc=0.0, ws=0.0;
     for(int i=0;i<12;i++){
       float fi=float(i); float an=fi*2.3999632; float rr=sqrt((fi+0.5)/12.0)*rad;
       float lt=luma(texture2D(uScene,uv+vec2(cos(an),sin(an))*rr*uTexel).rgb)+0.02;
       float w=1.0/(1.0+10.0*abs(lt-lc)/lc);
       acc+=lt*w; ws+=w; }
     float kq=clamp(lc/(acc/ws),0.6,1.7);
     float l0=luma(col);
     float mid=smoothstep(0.04,0.30,l0)*(1.0-smoothstep(0.62,0.95,l0));       /* midtones only: shadows keep their depth, highlights do not clip */
     float geo=smoothstep(0.35,0.85,s0.a);                                      /* the sky (alpha 0) is left alone */
     col*=pow(kq,V17_CLARITY*mid*geo);
   }
   /* (2) vibrance: lifts dull colours more than vivid ones, never touches near-white */
   float l1=luma(col); float mx=max(col.r,max(col.g,col.b)), mn=min(col.r,min(col.g,col.b)); float sat1=(mx-mn)/max(mx,0.001);
   col=mix(vec3(l1),col,1.0+V17_VIBRANCE*(1.0-sat1)*(1.0-smoothstep(0.75,1.0,l1)));
   /* (3) the presets without the 4K/8K grade get its ACES shoulder, warm halation and cool-shadow / warm-light split-tone, in smaller doses */
   if(uGrade<0.5){
     vec3 xa=col*0.9; vec3 aces=clamp((xa*(2.51*xa+0.03))/(xa*(2.43*xa+0.59)+0.14),0.0,1.0); col=mix(col,aces,V17_ACES);
     col+=texture2D(uBloom2,g).rgb*vec3(0.050,0.016,0.004)*uBloom2I*V17_HALO;
     col+=mix(vec3(-0.010,0.006,0.016),vec3(0.018,0.008,-0.016),smoothstep(0.2,0.8,l1))*V17_TONE*(1.0-0.5*uNight);
   }
   col=max(col,vec3(0.0));
 }
#endif
