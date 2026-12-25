# rehearse.sh <v0.29.0 saarthi-hub> <today's saarthi-hub>: the guide's way there and back between the two real hubs
set -eu; OLD=$1 NEW=$2; D=$(mktemp -d); cd $D; echo "mac t-node" > nodes; echo "c t-client" > clients
serve() { "$1" --listen 127.0.0.1:7811 --db hub.db --node-tokens nodes --client-tokens clients > log 2>&1 & P=$!; for i in $(seq 100); do nc -z 127.0.0.1 7811 2>/dev/null && return; sleep .1; done; cat log; exit 1; }
stop() { kill -TERM $P; wait $P && echo "exit 0" || echo "exit $?"; ls -s hub.db*; }
q() { sqlite3 -readonly hub.db "$1"; }
serve $OLD; sqlite3 hub.db "INSERT INTO nodes (id,name,version,first_seen_ms,last_seen_ms) VALUES ('n1','mac','0.29.0',1,1); INSERT INTO sessions (node_id,id,harness,cwd,transcript_path,launch,pid,account_label,status,started_ms,ended_ms) VALUES ('n1','own','claude-code','/w','/t','LAUNCH_BARE',1,'','SESSION_STATUS_IDLE',1,2);"
w() { sqlite3 hub.db "WITH RECURSIVE i(x) AS (SELECT $1 UNION ALL SELECT x+1 FROM i WHERE x<$2) INSERT INTO events (node_id,seq,session_id,time_ms,source,kind,payload,line_id) SELECT 'n1',x,'own',1,'EVENT_SOURCE_TRANSCRIPT','user',json_object('type','user','uuid','u'||x,'message',json_object('content','line '||x||printf('%.2000c','x'))),'u'||x FROM i"; }
w 1 300; echo "old hub"; stop
mkdir v1 && mv hub.db* v1/; $NEW migrate-v1 v1/hub.db hub.db; serve $NEW; echo "new hub"; stop; echo "lines: $(q 'select count(*) from records')"
mkdir v2 && mv hub.db* v2/; cp v1/hub.db* .; serve $OLD; w 301 400; echo "old hub again"; stop; echo "$(q 'pragma integrity_check') $(q 'select count(*) from events')"
mkdir v1b && mv hub.db* v1b/; $NEW migrate-v1 v1b/hub.db hub.db; serve $NEW; echo "new hub again"; stop; echo "lines: $(q 'select count(*) from records') $(q 'pragma integrity_check')"
cd /; rm -rf $D
