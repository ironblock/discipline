<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="logo/logo-dark.svg">
    <img alt="Discipline" src="logo/logo-light.svg" width="720">
  </picture>
</p>

# Discipline

Discipline is a set of dogmas and tools intended to optimize agentic coding workflows for open-source generative models running on consumer hardware.

**WARNING**
Discipline has had some encouraging tests, but it remains experimental. This is not a production-ready replacement for any tool or software.

## Why does Discipline exist?
Open models capable of running at "interactive" speeds on a gaming PC or MacBook will be less capable than proprietary "frontier" models running on powerful servers in a datacenter. The poor relative performance of "local" models has historically made them impractical for long-horizon software development.

Consumer hardware typically uses smaller memory configurations with slower formats than datacenter equivalents. A model’s weights and its KV cache may need to be quantized in order to fit on the device. This leads to a common tradeoff: higher model quality or longer context.

“API” versus “local” inference economics and constraints are almost exact opposites in every way:

|  | API | Local |
| ------------------- | ------------------------------------ | ----------------------------- |
| Concurrent sessions | Extremely high | Limited |
| Cache lifetime | 5 to 60 minutes, up to 2x input cost | Indefinite until out of space |
| Usage cost | Per token, more when not cached | Per kWh, more under load |
| Costs | Money, usage | Time, watts |
| Intelligence | Highest | Lower |
| Max context | 1M tokens (typical) | 1M tokens (131k typical) |

API-based inference is the winner by default, and all agentic coding harnesses cater to API models. Discipline exists to try and take advantage of some of these “inverted” facts for local inference to improve the viability of small models.

## How does Discipline work?
Given the strongest possible model with the shortest possible context, Discipline continually “forks” the session into ephemeral “interview” branches based on certain trigger conditions. The shared prefix makes “branching off the main timeline” a cheap action to take, and the interviews are used to invite the model to make detailed and structured notes about the “private knowledge” it gained as the result of an action taken, targeting “a future reader who was not there”. These notes are actually the model creating its own future session “compaction” as it goes along.

### Phased development
One of the earliest features added to Discipline was a notion of “phased” development. This can look something like Superpowers’ “plan, build, test” loop, but is intended to be a freeform system. Users should be able to define their own phases and suggested (or mandatory) transitions.

In all testing so far, “we’re in the planning phase” has been an effective way to focus a small model and prevent it from beginning implementation or taking any actions that it would judge to be “not planning related”.

### Judgement and Choice
Small models tend to “brute force” problems that a frontier model would have a clever ad-hoc script for. They may end up reading multiple files to arrive at a conclusion that can be explained simply and directly, and the process may not be linear.

Let’s say that a model chooses to ingest a 300kb HTML file containing API documentation when all it needs is a single definition. An interview should be able to ask “did you find what you were looking for? If so, can you make a note about what it was?”.

If the model is able to say “yes, this definition”, it creates an interesting design choice for Discipline. We might say that we want to preserve “runway” in our context, and it’s better to replace the model’s ingestion of those tokens with its much lighter summary. Or, we might say that it’s better to leave the documentation in context because it also contained other definitions that weren’t in focus *yet*, and those definitions may influence the next files the model reads.

A recurring theme in Discipline is that **judgement is the most difficult task**. In cases where mechanical determination or model judgement aren’t reliable, Discipline should aim to preserve the user’s ability to “garden” their session.

### How are these factors chosen?
The basic theory of operation draws directly on what factors are most limiting with self-served models:
- **Available context and prefill speeds:** Agentic coding sessions tend to ingest enormous portions of a given project. Models are trained to read enough to make good inference about all the inputs and outputs of their assigned task, but a single consumer GPU has much lower memory capacity than a four-to-eight GPU mesh in a datacenter.
- **Small model quality:** Small models are less capable, have less “diverse” output, tend to “specialize”, and may exhibit problem behaviors like “thinking loops” and “persistent/aggressive goal seeking”. They may require multiple iterations on the same problem to achieve a result that a stronger model could have achieved in “one shot”.
- **Quantization loss:** Models have their fidelity “coarsened” to try and preserve their next token probabilities without degrading their performance to the point of uselessness. Some quantization formats like EXL3 are exceptionally efficient. Others are very crude. “Task lossless” benchmark scores are not the same thing as “preserved capabilities”.
- **Decode speeds:** because all inference engines will reuse a cached “prefix”, and because prefill tends to be an order of magnitude faster than decode, most of the “wall-clock turn time” in agentic coding is determined by decode rate. This makes speculative decoding (EAGLE, MTP, DFlash 2, DSpark) extremely desirable, and it generally pairs very well with “mostly code” output. The time taken to verify drafted tokens can generally be much lower than the time it would take to determine them “normally”.

## Major Components
Discipline’s major packages, libraries, and tools tend to have carefully chosen names that are deliberately chosen to be slightly tongue-in-cheek, or have a “dual meaning”. This is not just done for entertainment value: there’s some rough evidence that suggests it avoids local minima in model weights, and prevents too loose an association between a general term and its meaning.

- [Diet](diet/), the rules and dogma: the Rust library and its two binaries, `diet` and `diet-drive`.
- [Exercise](exercise/), the reference harness: the surface a person drives a session from.

### Concepts and Interfaces:
- Regimen, the configuration: a TOML file that says what a session runs with, such as [`diet/drive/floor.toml`](diet/drive/floor.toml).
- Meditation, the compaction: the point where the session is rebuilt from its notes.

## Hardware and Model Selection
The capability of the very best open model can be roughly compared to the very best frontier model released six to eight months earlier. This is not a fair comparison, however. Model sizes are still growing, and GPU prices continue to increase. There is no realistic way to run [Kimi K3.1 Pro](https://huggingface.co/moonshotai/Kimi-K3.1-Pro) (2.8T A104B) at home. It requires similar data center hardware as proprietary models.

In a given hardware generation, a typical consumer GPU may have 16GB of GDDR6 versus 40GB of HBM2 in its datacenter equivalent.

Discipline uses the Nvidia RTX 3090 (24GB) and Apple M1 Max (32GB) to establish a "hardware floor" for candidate models. To qualify, a model must fit within that memory, do useful work, and run at "competitive" speeds. As of 2026, multiple open models qualify, and more are released every month.

Notable open models:
- Qwen 3.6 27B / 35B A3B
- Gemma 4 12B / 26B A4B / 31B
- Qwen 3.8 27B / Flash Next
- Muse Glimmer 30B
- Inkling 2 Mini 26B

As a rough target, "the most capable MoE model smaller than 40B parameters" tends to be best overall for most users.

These smaller models tend to perform better on less “mainstream” inference servers (eg. oMLX, Strata, ExLlamaV3, llama.cpp, ik_llama). It’s hard to generalize because all software development now moves so quickly.

## Getting started
To drive a session, read [`diet/drive/BEGIN.md`](diet/drive/BEGIN.md). Its **No model at hand** section runs a session end to end against a captured model reply, with no model server and no GPU.

For the desktop app on a Mac, download the [latest release](https://github.com/ironblock/discipline/releases/latest). Its notes say how to open it. To build the app yourself, run [`exercise/src-tauri/build.sh`](exercise/src-tauri/README.md). The app asks for a project folder and a model server when it first opens.

To change the code, read [`CONTRIBUTING.md`](CONTRIBUTING.md).
