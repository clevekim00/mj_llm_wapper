(() => {
  const titles = {training:'학습 중', registering:'Ollama 등록 중', ready:'등록 완료', retry:'등록 실패', failed:'학습 실패'};
  const start = $('#train-start'), retry = $('#train-retry'), chat = $('#train-chat');
  let timer, current, sequence = 0;
  function render({enabled,base,job}) {
    current = job;
    const busy = ['training','registering'].includes(job.phase);
    $('#train-base').textContent = enabled ? '기본 모델 · ' + base :
      'MJ_HUB_RUNTIME=ollama와 MJ_TRAIN_BASE를 설정하고 로컬 Ollama 주소로 허브를 시작하세요.';
    start.disabled = !enabled || busy;
    retry.hidden = job.phase !== 'retry';
    retry.disabled = false;
    chat.hidden = job.phase !== 'ready';
    $('#train-phase').textContent = titles[job.phase] || '시작 전';
    const bar = $('#train-progress');
    bar.max = job.total || 1;
    bar.value = job.step;
    $('#train-metrics').textContent = job.total
      ? Math.floor(job.step * 100 / job.total) + '% · ' + job.step + '/' + job.total +
        '단계 · 에포크 ' + job.epoch + '/' + job.epochs +
        (job.loss == null ? '' : ' · 최근 손실 ' + job.loss.toFixed(4)) : '';
    $('#train-message').textContent = job.phase === 'ready' ? 'llm:mj-' + job.id + ' · 첫 대화에서 모델을 로드합니다.' : job.message;
    if (busy) timer = setTimeout(() => request(), 1500);
  }
  async function request(payload, suffix = '') {
    const ticket = ++sequence;
    clearTimeout(timer);
    start.disabled = retry.disabled = true;
    try {
      const res = await api('/api/training' + suffix, payload ? {method:'POST',body:JSON.stringify(payload)} : {});
      const status = await res.json();
      if (ticket !== sequence) return;
      if (payload?.data) $('#train-file').value = '';
      render(status);
    } catch (error) {
      if (ticket !== sequence) return;
      toast(error.message);
      $('#train-message').textContent = error.message;
      timer = setTimeout(() => request(), 5000);
    }
  }
  $('#train-form').onsubmit = async event => {
    event.preventDefault();
    const file = $('#train-file').files[0];
    if (!file || file.size > 1048576) return toast('1 MiB 이하 JSONL 파일을 선택하세요.');
    if (current?.phase === 'retry' && !confirm('새 작업을 시작하면 이전 등록 재시도 버튼이 사라집니다. 계속할까요?')) return;
    try {
      const data = new TextDecoder('utf-8',{fatal:true}).decode(await file.arrayBuffer());
      await request({data, epochs:Number($('#train-epochs').value), rank:Number($('#train-rank').value), device:$('#train-device').value});
    } catch { toast('UTF-8 파일을 읽지 못했습니다.'); }
  };
  retry.onclick = () => request({id:current.id}, '/retry');
  chat.onclick = async () => {
    if (state.busy) return toast('현재 대화 응답을 기다려 주세요.');
    const id = 'llm:mj-' + current.id;
    await load();
    if (!state.routes.some(r=>r.id===id)) return toast('등록된 모델을 확인하세요.');
    $('#model-select').value = id;
    showView('chat');
    newChat();
    updateRoute();
  };
  $('[data-view="training"]').addEventListener('click', () => request());
})();
