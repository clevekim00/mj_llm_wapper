const form = $('#provider-form');
let versions = [];
const field = name => form.elements.namedItem(name);
const aliasOf = row => row.id.slice(4);

function renderProviders(rows) {
  versions = rows;
  const table = $('#provider-rows');
  table.replaceChildren();
  let requests = 0, tokens = 0, dollars = 0, unknown = 0;
  for (const row of rows) {
    const u = row.usage, o = row.options;
    requests += u.requests;
    tokens += u.tokens;
    dollars += u.usd;
    unknown += u.missing;
    const success = u.requests - u.failures;
    const tr = document.createElement('tr');
    const values = [
      [row.id,row.provider,row.model].join('\n'),
      (row.unavailable?'키 또는 엔진 확인':row.active?'사용 중':'보관')+' · '+row.version.slice(0,8)+(row.locked?' · 환경변수':''),
      [o.group||'—',o.dataset||'—','품질 '+(o.score??'—')].join('\n'),
      u.requests+'건 · 실패 '+u.failures+'건\n'+(success?Math.round(u.millis/success)+' ms':'—'),
      u.tokens+' 토큰\n$'+u.usd.toFixed(6)+' · 미산정 '+u.missing
    ];
    for(const value of values){
      const td=document.createElement('td');
      td.textContent=value;
      tr.append(td);
    }
    const controls=document.createElement('td');
    function button(label,action){
      const b=document.createElement('button');
      b.textContent=label;
      b.onclick=async()=>{
        b.disabled=true;
        try{await action()}catch(e){toast(e.message)}finally{b.disabled=false}
      };
      controls.append(b);
    }
    if(row.active&&!row.unavailable) button('연결 시험',async()=>{
      const external=['openai','gemini'].includes(row.provider);
      if(!confirm(row.provider+' / '+row.model+'에 “Reply OK”를 보냅니다.'+(external?' 외부 전송 및 과금이 발생할 수 있습니다.':'')+' 진행할까요?'))return;
      try{
        const response=await api('/v1/chat/completions',{method:'POST',body:JSON.stringify({
          model:row.id,stream:false,messages:[{role:'user',content:'Reply OK'}],
          metadata:{version:row.version,policy_profile:external?'external_allowed':'local_only'}
        })});
        const answer=await response.json();
        toast(answer.choices?.length?'응답을 받았습니다.':'텍스트 응답을 확인하세요.');
      } finally {await refreshProviders()}
    });
    if(!row.locked){
      button('편집',()=>{
        form.reset();
        const fields={alias:aliasOf(row),provider:row.provider,model:row.base||row.model,tuned:row.base?row.model:'',...o};
        for(const [k,v] of Object.entries(fields))field(k).value=v??'';
        updateKey();
        field('model').focus();
      });
      if(!row.active)button('복원',()=>changeProvider({action:'activate',alias:aliasOf(row),version:row.version}));
      if(row.active)button('삭제',async()=>{
        if(confirm(row.id+'의 모든 버전과 통계를 삭제할까요?'))await changeProvider({action:'delete',alias:aliasOf(row)});
      });
    }
    tr.append(controls);
    table.append(tr);
  }
  $('#usage-summary').textContent=rows.length
    ? requests+'건  ·  '+tokens.toLocaleString()+' 토큰  ·  추정 $'+dollars.toFixed(6)+'  ·  비용 미산정 '+unknown+'건'
    : '등록된 별칭이 없습니다. 아래에서 첫 모델을 연결하세요.';
}
async function refreshProviders(){
  renderProviders(await (await api('/api/providers')).json());
}
async function changeProvider(edit){
  if(state.busy)throw new Error('대화 응답 후 변경하세요.');
  const response=await api('/api/providers',{method:'POST',body:JSON.stringify(edit)});
  renderProviders(await response.json());
  if($('#model-select').value==='llm:'+edit.alias)newChat();
  await load();
  toast('설정을 적용했습니다.');
}
function updateKey(){
  const enabled=['openai','gemini'].includes(field('provider').value);
  field('key').disabled=!enabled;
  field('key').value='';
}
field('provider').onchange=updateKey;
updateKey();
form.onsubmit=async event=>{
  event.preventDefault();
  const data=Object.fromEntries(new FormData(form));
  const options={gpu:data.gpu==="true"};delete data.gpu;
  for(const k of ['group','dataset','score','input','output','peak_gb']){
    options[k]=['group','dataset'].includes(k)?data[k].trim():data[k]===''?null:Number(data[k]);
    delete data[k];
  }
  field('key').value='';
  try{
    await changeProvider({...data,action:'save',options});
    form.reset();updateKey();
  }catch(e){toast(e.message)}
};
$('#refresh-providers').onclick=()=>refreshProviders().catch(e=>toast(e.message));
$('[data-view="providers"]').addEventListener('click',$('#refresh-providers').onclick);
$('#auto-form').onsubmit=async event=>{
  event.preventDefault();
  if(state.busy)return;
  const data=new FormData(event.target);
  const metadata={group:data.get('group').trim(),strategy:data.get('strategy'),
    policy_profile:data.has('external')?'external_allowed':'local_only'};
  try{
    if(metadata.strategy==='hardware'){
      if(data.get('limit'))metadata.max_memory_gb=Number(data.get('limit'));
      metadata.prefer_gpu=data.has('prefer');
    }
    const response=await api('/api/providers/preview',{method:'POST',body:JSON.stringify({metadata})});
    const {version}=await response.json();
    await load();
    const match=state.routes.find(route=>route.mj.version===version);
    if(!match||state.busy)throw Error('모델 목록을 새로고침하고 다시 시도하세요.');
    $('#model-select').value=match.id;
    showView('chat');
    newChat();
    updateRoute();
  }catch(e){toast(e.message)}
};
