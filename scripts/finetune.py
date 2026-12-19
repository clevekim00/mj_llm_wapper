"""Offline supervised LoRA training for local Hugging Face causal LMs."""
import argparse
import json
import math
import os
from pathlib import Path
import random
import tempfile


def run():
    parser = argparse.ArgumentParser(prog="mj-local-llm-hub train")
    parser.add_argument("--base", required=True, type=Path)
    parser.add_argument("--data", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--epochs", type=int, default=1)
    parser.add_argument("--rank", type=int, default=8)
    parser.add_argument("--lr", type=float, default=0.0002)
    parser.add_argument("--max-length", type=int, default=512)
    parser.add_argument("--device", choices=["cpu", "mps", "cuda"], default="cpu")
    args = parser.parse_args()
    if args.output.exists() or not args.base.is_dir() or not args.data.is_file():
        parser.error("Provide local model and data paths and a new output directory")
    if min(args.rank, args.epochs, args.max_length) < 1 or not 0 < args.lr <= 1:
        parser.error("Invalid rank, epochs, length or learning rate")
    os.environ["HF_HUB_OFFLINE"] = "1"
    import torch
    from torch import nn
    from transformers import AutoModelForCausalLM, AutoTokenizer
    from safetensors.torch import save_file

    class Adapter(nn.Module):
        def __init__(self, layer):
            super().__init__()
            self.base = layer
            self.a = nn.Linear(layer.in_features, args.rank, bias=False)
            self.b = nn.Linear(args.rank, layer.out_features, bias=False)
            nn.init.zeros_(self.b.weight)

        def forward(self, x):
            return self.base(x) + self.b(self.a(x))

    torch.manual_seed(42)
    rng = random.Random(42)
    tokenizer = AutoTokenizer.from_pretrained(args.base, local_files_only=True)
    model = AutoModelForCausalLM.from_pretrained(
        args.base, local_files_only=True, use_safetensors=True, dtype=torch.float32)
    limit = min(args.max_length, getattr(model.config, "max_position_embeddings", args.max_length))
    examples = []
    with args.data.open(encoding="utf8") as data:
        for n, line in enumerate(data, 1):
            row = json.loads(line)
            if not all(isinstance(row.get(k), str) and row[k].strip() for k in ("prompt", "response")):
                raise ValueError(f"Invalid prompt or response at line {n}")
            if tokenizer.chat_template:
                prefix = tokenizer.apply_chat_template(
                    [{"role": "user", "content": row["prompt"]}],
                    tokenize=False, add_generation_prompt=True)
                x = tokenizer.encode(prefix, add_special_tokens=False)
            else:
                x = tokenizer.encode(row["prompt"])
            y = tokenizer.encode(row["response"], add_special_tokens=False)
            if tokenizer.eos_token_id is not None:
                y.append(tokenizer.eos_token_id)
            if not x or not y or len(x) + len(y) > limit:
                raise ValueError(f"Empty tokens or length over {limit} at line {n}")
            examples.append((x+y, [-100]*len(x)+y))
    if not examples:
        raise ValueError("Empty training dataset")
    model.requires_grad_(False)
    adapters = {}
    for name, layer in list(model.named_modules()):
        if name.endswith((".q_proj", ".v_proj")) and isinstance(layer, nn.Linear):
            adapters[name] = Adapter(layer)
            model.set_submodule(name, adapters[name])
    if not adapters:
        raise ValueError("Model needs linear q_proj and v_proj layers")
    model.to(args.device).train()
    params = [p for p in model.parameters() if p.requires_grad]
    optimizer = torch.optim.AdamW(params, lr=args.lr)
    losses = []
    for epoch in range(args.epochs):
        rng.shuffle(examples)
        total = 0.
        for index, (ids, labels) in enumerate(examples, 1):
            optimizer.zero_grad(set_to_none=True)
            loss = model(input_ids=torch.tensor([ids], device=args.device),
                         labels=torch.tensor([labels], device=args.device), use_cache=False).loss
            if not math.isfinite(loss.item()):
                raise ValueError("Non-finite training loss")
            loss.backward()
            nn.utils.clip_grad_norm_(params, 1.0, error_if_nonfinite=True)
            optimizer.step()
            total += loss.item()
            print("MJ_STEP " + json.dumps([epoch * len(examples) + index, epoch + 1, loss.item()]), flush=True)
        losses.append(total / len(examples))
        print(f"epoch={epoch+1} loss={losses[-1]:.6f}", flush=True)
    model.cpu().eval()
    weights = {}
    with torch.no_grad():
        for name, adapter in adapters.items():
            weights[name+".a"] = adapter.a.weight.detach()
            weights[name+".b"] = adapter.b.weight.detach()
            adapter.base.weight.addmm_(adapter.b.weight, adapter.a.weight)
            model.set_submodule(name, adapter.base)
    if not any(t.count_nonzero() for k,t in weights.items() if k.endswith(".b")):
        raise ValueError("No LoRA updates")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=args.output.parent) as staging:
        out = Path(staging) / "result"
        out.mkdir()
        save_file(weights, out / "lora.safetensors")
        model.save_pretrained(out / "merged", safe_serialization=True)
        tokenizer.save_pretrained(out / "merged")
        report = dict(base=args.base.name, samples=len(examples), steps=len(examples)*args.epochs,
                      rank=args.rank, lr=args.lr, train_loss=losses, seed=42)
        (out / "training.json").write_text(json.dumps(report, indent=2))
        (out / "Modelfile").write_text("FROM ./merged\n")
        out.rename(args.output)


if __name__ == "__main__":
    run()
