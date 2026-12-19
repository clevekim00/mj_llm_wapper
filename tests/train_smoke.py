import tempfile
import subprocess
import sys
import json
from pathlib import Path

import torch
from tokenizers import Tokenizer, models, pre_tokenizers
from transformers import LlamaConfig, LlamaForCausalLM, PreTrainedTokenizerFast

torch.manual_seed(7)
with tempfile.TemporaryDirectory() as temp:
    root = Path(temp)
    base = root / "base"
    out = root / "out"
    tok = Tokenizer(models.WordLevel({"[UNK]":0,"[EOS]":1,"hi":2,"hello":3}, unk_token="[UNK]"))
    tok.pre_tokenizer = pre_tokenizers.Whitespace()
    PreTrainedTokenizerFast(tokenizer_object=tok, eos_token="[EOS]", unk_token="[UNK]").save_pretrained(base)
    model = LlamaForCausalLM(LlamaConfig(vocab_size=4, hidden_size=16, intermediate_size=32,
        num_hidden_layers=1, num_attention_heads=2, num_key_value_heads=2, eos_token_id=1))
    model.save_pretrained(base)
    data = root / "train.jsonl"
    data.write_text('{"prompt":"hi","response":"hello"}\n')
    cmd = [*sys.argv[1:], "--base", str(base), "--data", str(data), "--output", str(out),
           "--epochs","5","--lr","0.02","--rank","2"]
    subprocess.run(cmd, check=True)
    trained = LlamaForCausalLM.from_pretrained(out / "merged")
    assert not torch.equal(model.model.layers[0].self_attn.v_proj.weight,trained.model.layers[0].self_attn.v_proj.weight)
    assert torch.equal(model.lm_head.weight,trained.lm_head.weight)
    assert (out / "lora.safetensors").stat().st_size
    losses = json.loads((out / "training.json").read_text())["train_loss"]
    assert losses[-1] < losses[0]
    assert subprocess.run(cmd,stderr=subprocess.DEVNULL).returncode != 0
    print("Training, reload and overwrite checks passed")
