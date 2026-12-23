{
const a=[32,30,30,28,33,32,31,31,31,37,37,37,31,31,31,26,26,27,29,33,29,15,19,15,23,23,23,24,29,29,27,27,27,30,30,30],b=[13,13,12,11,11,7,11,11,11,15,15,14,6,6,6,8,8,9,11,13,8,7,7,7,9,9,9,8,6,6,6,9,9,7,7,6];
const s=document.getElementById('chart');
const draw=()=>{const W=s.clientWidth,H=s.clientHeight,t=30,y=v=>t+(40-v)/40*(H-t-28),g=W/36,r=Math.min(8,g*.36),x=i=>g*(i+.5);
s.innerHTML=`<rect x="0" y="${y(20)}" width="${W}" height="${H-28+0-y(20)}" fill="var(--card)" rx="0"/><line x1="0" x2="${W}" y1="${y(20)}" y2="${y(20)}" stroke="var(--ink)" stroke-width="2"/>`+a.map((v,i)=>`<line x1="${x(i)}" x2="${x(i)}" y1="${y(v)}" y2="${y(b[i])}" stroke="var(--rule)" stroke-width="2"/><circle cx="${x(i)}" cy="${y(v)}" r="${r}" fill="var(--bad)"/><circle cx="${x(i)}" cy="${y(b[i])}" r="${r}" fill="var(--good)"/>`).join('')+`<text x="0" y="16" class="bad-label">Tests only</text><text x="0" y="${H-8}" class="good-label">Tests and CRAPy</text><text x="${W}" y="${y(20)+18}" text-anchor="end">Limit 20</text>`};
const ro=new ResizeObserver(draw);ro.observe(s);
document.addEventListener('click',async e=>{const k=e.target.dataset?.c;if(!k)return;const n=document.getElementById(k);try{await navigator.clipboard.writeText(n.textContent);e.target.textContent='Copied'}catch{getSelection().selectAllChildren(n);e.target.textContent='Selected'}setTimeout(()=>e.target.textContent='Copy',1600)});
}
