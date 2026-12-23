const vm = require('node:vm');
const assert = require('node:assert/strict');
const nodes = {};
const get = id => nodes[id] ??= {
  addEventListener(name,fn){this[name]=fn},focus(){},value:'',
  classList:{add(){},remove(){}},options:[],
  replaceChildren(){this.options=[]},add(option){this.options.push(option)}
};
const calls=[];
const context = {
  document:{querySelector:get,querySelectorAll:()=>[],createElement:()=>({})},
  Option:class {constructor(text,value){Object.assign(this,{text,value})}},
  window:{confirm:()=>false},
  fetch:async (path,options)=>{
    calls.push([path,JSON.parse(options.body)]);
    return {ok:true,json:async()=>({choices:[{message:{content:'답변'}}]})};
  }
};
const code=require('node:fs').readFileSync('web/app.js','utf8');
vm.runInNewContext(code.replace(/load\(\);\s*$/, '')+';globalThis.store=state;',context);
(async()=>{
  const s=context.store;
  s.models=[{capabilities:['chat'],installed:true,runtime_model:'local'}];
  s.routes=[{id:'llm:test',mj:{provider:'openai',external:true,target:'example'}}];
  context.renderModels();
  const select=get('#model-select');
  assert.equal(select.options.length,2);
  s.messages=[{role:'user',content:'private'}];
  select.value='llm:test';
  select.change();
  assert.equal(s.messages.length,0);
  get('#prompt').value='hello';
  const submit=()=>get('#composer').submit({preventDefault(){}});
  await submit();
  assert.equal(calls.length,0);
  context.window.confirm=()=>true;
  await submit();
  assert.equal(calls[0][0],'/v1/chat/completions');
  assert.equal(calls[0][1].metadata.policy_profile,'external_allowed');
  assert.equal(calls[0][1].messages.length,1);
  assert.equal(s.messages[1].content,'답변');
  s.routes[0].mj.external=false;
  select.change();
  get('#context-on').checked=true;
  get('#context-budget').value='512';
  get('#context-terms').value='A=가,B=나';
  get('#prompt').value='second';
  await submit();
  assert.equal(calls[1][1].metadata.policy_profile,'local_only');
  assert.equal(calls[1][1].metadata.context.glossary[1],'B=나');
  assert.equal(calls[1][1].metadata.context.max_bytes,512);
  console.log('Web route checks passed');
})().catch(e=>{console.error(e);process.exitCode=1});

const panel={};
const element=key=>panel[key]??={
  children:[],append(child){this.children.push(child)},replaceChildren(){this.children=[]},
  addEventListener(){},elements:{namedItem:name=>element(name)}
};
const ui={
  $:element,document:{createElement:()=>({children:[],append(child){this.children.push(child)}})},
  toast:message=>{throw Error(message)}
};
vm.runInNewContext(require('node:fs').readFileSync('web/providers.js','utf8'),ui);
ui.renderProviders([{id:'llm:example',active:true,version:'12345678',provider:'ollama',
  model:'<script>',options:{group:'test'},usage:{requests:2,failures:1,tokens:5,millis:10,usd:0.1,missing:0}}]);
assert.match(element('#usage-summary').textContent,/5 토큰/);
assert.equal(element('#provider-rows').children[0].children[0].textContent,'llm:example\nollama\n<script>');
assert.equal(element('#provider-rows').children[0].children[5].children.length,3);
