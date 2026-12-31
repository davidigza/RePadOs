"""Private, network-free RMC test guest. Only virtual display and input operations."""
import argparse
import json
from pathlib import Path
import socket
import time

cli=argparse.ArgumentParser()
cli.add_argument('run')
cli.add_argument('action',choices=['screen','tap','click','escape','devices'])
cli.add_argument('coords',type=int,nargs='*')
args=cli.parse_args()
if not args.run.isalnum():
    cli.error('invalid lab name')
root=Path('logs/rmc2a-vm').resolve()
directory=root/args.run
sock=directory/'lab.sock'
if sock.resolve()!=sock or not sock.is_socket():
    cli.error('no private cinema lab')
client=socket.socket(socket.AF_UNIX)
client.settimeout(5)
client.connect(str(sock))
stream=client.makefile('rb')
assert 'QMP' in json.loads(stream.readline())

def request(cmd, **params):
    client.sendall((json.dumps(dict(execute=cmd,arguments=params))+'\n').encode())
    while True:
        reply=json.loads(stream.readline())
        if 'error' in reply:
            raise RuntimeError(reply['error'])
        if 'return' in reply:
            return reply['return']

request('qmp_capabilities')
if args.action=='devices':
    print(request('query-mice'))
    schema={x['name']:x for x in request('query-qmp-schema')}
    for x in schema.values():
        for v in x.get('variants',[]):
            if v['case']=='mtt':
                print(schema[schema[v['type']]['members'][0]['type']])
    for x in schema.values():
        if x['meta-type']=='enum' and any(m.get('name')=='begin' for m in x.get('members',[])):
            print(x)
elif args.action=='screen':
    name=f'frame-{time.time_ns()}.ppm'
    request('screendump',filename=name)
    print(directory/name)
elif args.action=='escape':
    request('send-key',keys=[dict(type='qcode',data='esc')])
else:
    x,y,width,height=args.coords
    if not (0 <= x < width and 0 <= y < height):
        cli.error('outside virtual panel')
    x,y=32767*x//width,32767*y//height
    for down in (True,False):
        if args.action=='tap':
            def mt(kind,axis,value):
                return dict(type='mtt',data=dict(type=kind,slot=0,
                    **{'tracking-id':2 if down else -1,'axis':axis,'value':value}))
            events=[mt('begin','x',x),mt('data','x',x),mt('data','y',y)] if down else [mt('end','x',x)]
        else:
            events=[dict(type='abs',data=dict(axis=a,value=v)) for a,v in [('x',x),('y',y)]]
            events.append(dict(type='btn',data=dict(button='left',down=down)))
        request('input-send-event',events=events)
        time.sleep(.09)
