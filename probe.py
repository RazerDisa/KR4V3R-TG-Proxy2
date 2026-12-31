import subprocess,struct,json
from concurrent.futures import ThreadPoolExecutor as P
def sh(*a,inp=None):
    try: return subprocess.run(a,input=inp,capture_output=True,timeout=14).stdout
    except Exception as e: return b''
def ask(url,name):
    q=struct.pack('>6H',0,0x100,1,0,0,0)+b''.join(bytes([len(p)])+p.encode() for p in name.split('.'))+b'\0\0\1\0\1'
    r=sh('curl','-sS','-m','8','-H','content-type: application/dns-message','-H','accept: application/dns-message','--data-binary','@-',url,inp=q)
    if len(r)<12 or r[:3]!=b'\0\0\x81': return 'bad:'+repr(r[:40])
    n=struct.unpack('>H',r[6:8])[0];i=len(q);out=[]
    for _ in range(n):
        while r[i] and r[i]<192: i+=r[i]+1
        i+=2 if r[i]>=192 else 1
        t,_,_,l=struct.unpack('>HHIH',r[i:i+10]);i+=10
        if t==1: out.append('.'.join(map(str,r[i:i+4])))
        i+=l
    return out
D={'cloudflare':'https://1.1.1.1/dns-query'}
D.update({h:f'https://{h}/dns-query' for h in ['d.webshiftvpn.ru','dns.nullsproxy.com','dns.geohide.ru:444','dns.mafioznik.xyz','router.comss.one','dns.malw.link','dns.dns-ai.ru','magicdns.ru','dns.astracat.ru','dns.geohide.ru','xbox-dns.ru','dns.comss.one']})
N=['chatgpt.com','auth.openai.com','api.openai.com','cdn.oaistatic.com','files.oaiusercontent.com','gemini.google.com']
def one(x):
    d,n=x;ips=ask(D[d],n);t=''
    if isinstance(ips,list) and ips:
        t=sh('curl','-s','-m','8','--resolve',f'{n}:443:{ips[0]}','-o','/dev/null','-w','%{http_code} tls=%{ssl_verify_result} %{time_total}s',f'https://{n}/').decode()
        if n=='chatgpt.com':
            r=sh('curl','-s','-m','8','--resolve',f'{n}:443:{ips[0]}',f'https://{n}/cdn-cgi/trace').decode()
            t+=' '+' '.join(l for l in r.split() if l.startswith(('loc=','colo=')))
    return f'{d:18} {n:26} {ips} {t}'
with P(12) as p:
    for l in p.map(one,[(d,n) for d in D for n in N]): print('R',l,flush=True)
for h in ['d.webshiftvpn.ru','dns.malw.link','magicdns.ru','dns.astracat.ru']:
    print('R',h,ask(D['cloudflare'],h),subprocess.run(['curl','-sS','-m','6','-o','/dev/null','-w','%{http_code}',f'https://{h}/dns-query'],capture_output=True,text=True),flush=True)
