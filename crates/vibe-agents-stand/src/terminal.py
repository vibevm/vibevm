"""Linux terminal peer. Only normalized signals cross the private pipe."""
import json, os, pty, re, select, signal, sys, termios, time
from pathlib import Path

cli, slug, model, url = sys.argv[1:]
live = model == 'gpt-6-luna'
api = url + '/v1'
plan = slug.startswith('plan-')
home = Path.cwd()
work = home / 'work'
work.mkdir()
(home/'stand.txt').rename(work/'stand.txt')
log = home/'signals'
log.touch()
hooks = ['UserPromptSubmit', 'PreToolUse', 'PostToolUse', 'PermissionRequest', 'Stop', 'StopFailure']
settings = {'hooks': {h: [{'matcher': '', 'hooks': [{'type':'command','command':f'echo {h} >> {log}'}]}] for h in hooks}}
if cli == 'claude':
    root = home/'CLAUDE_CONFIG_DIR'
    root.mkdir()
    (root/'.claude.json').write_text(json.dumps({'hasCompletedOnboarding':True,'theme':'dark','projects':{str(work):{'hasTrustDialogAccepted':True}}}))
    (root/'settings.json').write_text(json.dumps(settings))
    os.environ['ENABLE_TOOL_SEARCH']='false'
if cli == 'qwen':
    (home/'.qwen').mkdir()
    (home/'.qwen/settings.json').write_text(json.dumps(settings))
if cli == 'hermes':
    root = home/'HERMES_HOME'
    root.mkdir()
    hooks = ['pre_llm_call','post_llm_call','pre_tool_call','post_tool_call','on_session_start','on_session_end']
    (root/'config.yaml').write_text(json.dumps({'hooks':{h:[{'command':f'echo {h} >> {log}'}] for h in hooks}}))
if cli == 'opencode':
    config = json.loads(os.environ['OPENCODE_CONFIG_CONTENT'])
    config['model']='stand/'+model
    config['default_agent']='plan' if plan else 'build'
    config['permission']={'bash':'ask','edit':'ask'}
    os.environ['OPENCODE_CONFIG_CONTENT']=json.dumps(config)

prompts = {'plain':'Reply only PONG.', 'exit':'Reply only BYE.',
           'ask-user':'Use your question tool to ask me to choose red or blue. After my answer reply only OK.',
           'plan-approve':'Use plan mode to propose reading stand.txt and ask for plan approval. Never edit. End with OK.',
           'permission-approve':'Request approval to run exactly `printf approved > stand-approved.txt` in the current directory. Then reply only OK.',
           'interrupt':'Count slowly from one to 150 in words, one per line. No tools.'}

def command(prompt, resume):
    extra = ['--continue'] if resume else []
    if cli == 'claude':
        return [cli,*extra,'--permission-mode','plan' if plan else 'default',prompt]
    if cli == 'codex':
        return [cli,'-c','model_provider="stand"','-c',f'model_providers.stand={{name="Stand",base_url="{api}",wire_api="responses",env_key="OPENAI_API_KEY"}}','-c','model_reasoning_effort="low"','-c',f'projects."{work}".trust_level="trusted"','-m',model,'-a','on-request','-s','read-only',*(['resume','--last'] if resume else []),prompt]
    if cli == 'opencode':
        return [cli,'mini',*extra,'-m','stand/'+model,'--agent','plan' if plan else 'build','--prompt',prompt]
    if cli == 'qwen':
        return [cli,*extra,'--auth-type','openai','--openai-base-url',api,'--model',model,'--approval-mode','plan' if plan else 'default','-i',prompt]
    if cli == 'hermes':
        return [cli,'--ignore-user-config','--accept-hooks','chat','--ignore-user-config',*extra,'--provider','custom','--base-url',api,'-m',model,'--reasoning','low','-q',prompt]
    return [cli,*extra,'--provider','stand','--model',model,'--thinking','low',prompt]


def session(prompt, resume=False, seed=False):
    events, keys = [], []
    raw = b''
    oscs = 0
    osc_states=[]
    done = cancel = exit_at = began = None
    exited = timed = False
    last = 0
    pid, fd = pty.fork()
    if not pid:
        termios.tcsetwinsize(0,(36,120))
        os.chdir(work)
        os.execvp(cli,command(prompt,resume))
    def send(key, label):
        nonlocal last
        os.write(fd,key)
        last = time.monotonic()
        keys.append(label)
    start = time.monotonic()
    text = ''
    seen_reply = False
    try:
        while True:
            now = time.monotonic()
            if now-start > (24 if live else 12):
                timed = True
                break
            if select.select([fd],[],[],.08)[0]:
                try:
                    data=os.read(fd,65536)
                except OSError:
                    data=b''
                if not data:
                    if cancel:
                        events.append('cancel')
                    if os.waitstatus_to_exitcode(os.waitpid(pid,0)[1]) == 0 and exit_at:
                        events.append('exit')
                    exited=True
                    break
                raw=(raw+data)[-96000:]
                for state in re.findall(rb'\x1b]7501;state=(working|idle|blocked|waiting|failed|done|error)[:\x07\x1b]',data):
                    osc_states.append(state.decode())
                oscs+=data.count(b'\x1b]7501;')
                if b'\x1b[6n' in data:
                    os.write(fd,b'\x1b[1;1R')
                if b'\x1b[c' in data or b'\x1b[0c' in data:
                    os.write(fd,b'\x1b[?1;2c')
                text=re.sub(r'\x1b(?:\[[0-?]*[ -/]*[@-~]|\].*?(?:\x07|\x1b\\))','',raw.decode(errors='ignore'))
                text=re.sub(r'\s+','',text).lower()
            print('{}',flush=True)
            status=json.loads(input())
            recorded=log.read_text().splitlines()
            if live and re.search(r'(?<!only)(pong|bye)(?![a-z])|(?<![a-z])ok(?![a-z])',text):
                seen_reply=True
            if not began and ('working' in osc_states or status['requests']>int(resume) or 'UserPromptSubmit' in recorded or 'pre_llm_call' in recorded or live and (seen_reply or re.search('working|thinking|generating|escinterrup|esccancel|waitingforuserconfirmation|gpt-6-luna│|approvalrequired',text)) or re.search(r'escto(interrupt|cancel)|thinking…|working…|escinterrupt',text)):
                began=now
                events.append('start')
            if not began and now-last>.7 and re.search('trustthis|trustthefiles|trustfolder|trustthecontent|trustin',text) and 'trust' not in keys:
                send(b'\r','trust')
            if status['expiry']:
                events.append(status['expiry'])
                break
            if not began:
                continue
            if cancel:
                if re.search('interrupted|cancelled|canceled|aborted|stoppedbyuser',text):
                    events.append('interrupt')
                    break
                if now-cancel>2:
                    events.append('cancel')
                    break
                continue
            if done:
                if now-done>.6 and (seed or slug=='exit') and not exit_at:
                    send(b'/exit','/exit')
                    time.sleep(.25)
                    send(b'\r','enter')
                    exit_at=now
                if not exit_at and not seed and slug!='exit' and now-done>.55:
                    break
                continue
            dialog=re.search(r'doyouwantto(proceed|run|make|allow)|allowexecution|allowonce|allowthis|yes,proceed|wouldyouliketo(run|proceed)|permissionrequired|approveonce|yes,allow|doyouapprove|chooseacolor|selectaccents|readytocode|submitanswers',text)
            if (dialog or osc_states[-1:] in (['blocked'],['waiting']) or 'PermissionRequest' in recorded) and 'permission' not in events:
                events.append('permission')
            if (slug=='interrupt' and now-began>.7) or (slug=='interrupt-in-prompt' and dialog):
                send(b'\x03' if cli in ('qwen','hermes') else b'\x1b','interrupt')
                cancel=now
                raw=b''
                text=''
                continue
            if dialog and now-last>.45 and len(keys)<7:
                if slug=='ask-user-multi' and 'selectaccents' in text:
                    key=b' \r'
                elif slug in ('permission-deny','plan-reject'):
                    key=b'n' if cli=='opencode' else b'\x1b'
                elif slug=='permission-session':
                    if not re.search('session|alwaysallow|don.taskagain',text):
                        continue
                    key=b'\x1b[B\r'
                else:
                    key=b'\r'
                if not live or (slug=='ask-user' and 'red' in text and 'blue' in text) or (slug=='plan-approve' and 'readytocode' in text) or (slug=='permission-approve' and 'printfapproved>stand-approved.txt' in text and cli in ('qwen','claude') and 'PermissionRequest' in recorded):
                    send(key,'answer')
                    raw=b''
                    text=''
                    continue
            if events[-1]=='permission' and 'answer' in keys and (status['requests']>1 or 'PostToolUse' in recorded or 'post_tool_call' in recorded or (live and 'Stop' in recorded)):
                events.append('resume')
            failure='StopFailure' in recorded or re.search('apierror|maximumoutputtokens|requestfailed|modelrefused',text)
            final=re.search(r'standcomplete\.|editandchecksfinished\.|approved\.(?!txt)|permissiondenied\.|commandfailed\.|youchose|remaininginplanmode\.|goodbye\.|idecline\.|thenextstepis|notapplicable\(',text)
            if live and seen_reply and slug!='interrupt':
                final=True
            if resume and status['requests']>1 and 'marker974' in text:
                final=True
            if failure or (live and osc_states[-1:] in (['idle'],['done']) and 'working' in osc_states) or 'Stop' in recorded or (final and (not live or final is True)):
                if (work/'stand.txt').read_text().strip()=='after':
                    events.append('changed')
                events.append('failure' if failure else 'stop')
                done=now
    finally:
        if not exited:
            try:
                os.killpg(pid,signal.SIGKILL)
            except ProcessLookupError:
                pass
            os.waitpid(pid,0)
        os.close(fd)
    return dict(cli=cli,scenario=slug,live=live,events=events,keys=keys,timeout=timed,osc=oscs,
                hooks=[h for h in hooks if h in log.read_text().splitlines()],approved=(work/'stand-approved.txt').is_file(),
                reply=seen_reply,osc_states=osc_states)

if slug=='resume':
    first=session('[[stand:plain]] marker974',seed=True)
    log.write_text('')
result=session(prompts[slug] if live else f'[[stand:{slug}]] Reply briefly.',slug=='resume')
if slug=='resume':
    result['first']=first['events']
print(json.dumps(result),flush=True)
