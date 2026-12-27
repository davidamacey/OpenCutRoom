/**
 * The models OpenCutRoom's features can use through Hearth, OpenSpeakers, the OpenTranscribe engine and OpenProcessor.
 * Each licence was read on its publisher's page on 2026-12-27; NOTICE and docs-site/docs/about.md list the same.
 */

export const TERMS = {
  open: 'Open source',
  credit: 'Open licence, credit required',
  restricted: 'Not open source',
} as const;

export interface AiModel {
  name: string;
  by: string;
  licence: string;
  /** The licence, or the publisher's page that states it. */
  href: string;
  terms: keyof typeof TERMS;
  /** What a restricted licence limits. */
  note?: string;
  /** The line the licence asks to be shown. */
  credit?: string;
}

const hf = (repo: string) => `https://huggingface.co/${repo}`;
const SAM_NOTE = 'Commercial use is not ruled out; military, nuclear and weapons uses are.';

export const AI_MODELS: { use: string; models: AiModel[] }[] = [
  {
    use: 'Pictures and video (Hearth)',
    models: [
      {
        name: 'LTX-2.5',
        by: 'Lightricks',
        licence: 'LTX-2.x Community License Agreement',
        href: 'https://github.com/Lightricks/LTX-2/blob/main/LICENSE-2_x',
        terms: 'restricted',
        note: 'Organisations with a yearly revenue of 10 million US dollars or more need a paid licence for commercial use.',
      },
      {
        name: 'FLUX.3 Image Klein',
        by: 'Black Forest Labs',
        licence: 'FLUX Kommunity License',
        href: `${hf('black-forest-labs/flux-3-image-klein')}/blob/main/LICENSE.md`,
        terms: 'restricted',
        note: 'Non-commercial use; commercial use of its pictures only below a yearly revenue of 5 million US dollars.',
      },
      {
        name: 'FLUX.2 dev and FLUX.2 klein 9B',
        by: 'Black Forest Labs',
        licence: 'FLUX Non-Commercial License',
        href: 'https://github.com/black-forest-labs/flux2/blob/main/model_licenses/LICENSE-FLUX-NON-COMMERICAL',
        terms: 'restricted',
        note: 'The model may be run for non-commercial purposes only.',
      },
      {
        name: 'FLUX.2 klein 4B',
        by: 'Black Forest Labs',
        licence: 'Apache-2.0',
        href: hf('black-forest-labs/FLUX.2-klein-4B'),
        terms: 'open',
      },
      {
        name: 'Qwen-Image 2512',
        by: 'Qwen',
        licence: 'Apache-2.0',
        href: hf('Qwen/Qwen-Image-2512'),
        terms: 'open',
      },
    ],
  },
  {
    use: 'Music and sound effects (Hearth)',
    models: [
      {
        name: 'ACE-Step 1.5 XL turbo',
        by: 'ACE-Step',
        licence: 'MIT',
        href: hf('ACE-Music/acestep-v15-xl-turbo'),
        terms: 'open',
      },
      {
        name: 'MOSS-SoundEffect v2.0',
        by: 'OpenMOSS',
        licence: 'Apache-2.0',
        href: hf('OpenMOSS-Team/MOSS-SoundEffect-v2.0'),
        terms: 'open',
      },
    ],
  },
  {
    use: 'Voices (OpenSpeakers)',
    models: [
      {
        name: 'Kokoro 82M',
        by: 'hexgrad',
        licence: 'Apache-2.0',
        href: hf('hexgrad/Kokoro-82M'),
        terms: 'open',
      },
      {
        name: 'Qwen3-TTS',
        by: 'Qwen',
        licence: 'Apache-2.0',
        href: hf('Qwen/Qwen3-TTS-12Hz-1.7B-CustomVoice'),
        terms: 'open',
      },
      {
        name: 'Orpheus 3B',
        by: 'Canopy Labs',
        licence: 'Apache-2.0',
        href: hf('canopylabs/orpheus-3b-0.1-ft'),
        terms: 'open',
      },
      {
        name: 'CosyVoice 2',
        by: 'FunAudioLLM',
        licence: 'Apache-2.0',
        href: hf('FunAudioLLM/CosyVoice2-0.5B'),
        terms: 'open',
      },
      {
        name: 'Parler-TTS mini',
        by: 'Parler-TTS',
        licence: 'Apache-2.0',
        href: hf('parler-tts/parler-tts-mini-v1'),
        terms: 'open',
      },
      {
        name: 'Dia 1.6B',
        by: 'Nari Labs',
        licence: 'Apache-2.0',
        href: hf('nari-labs/Dia-1.6B-0626'),
        terms: 'open',
      },
      {
        name: 'VibeVoice',
        by: 'Microsoft',
        licence: 'MIT',
        href: hf('microsoft/VibeVoice-Realtime-0.5B'),
        terms: 'open',
      },
      {
        name: 'Chatterbox',
        by: 'Resemble AI',
        licence: 'MIT',
        href: hf('ResembleAI/chatterbox'),
        terms: 'open',
      },
      {
        name: 'F5-TTS',
        by: 'SWivid',
        licence: 'CC-BY-NC-4.0',
        href: hf('SWivid/F5-TTS'),
        terms: 'restricted',
        note: 'Non-commercial use only. Versions for other languages have licences of their own.',
      },
      {
        name: 'Fish Audio S2 Pro',
        by: 'Fish Audio',
        licence: 'Fish Audio Research License',
        href: `${hf('fishaudio/s2-pro')}/blob/main/LICENSE.md`,
        terms: 'restricted',
        note: 'Research and non-commercial use only; commercial use needs a licence from Fish Audio.',
        credit: 'Built with Fish Audio',
      },
    ],
  },
  {
    use: 'Transcripts and sound tools (OpenTranscribe engine)',
    models: [
      {
        name: 'Parakeet TDT 0.6B v2 and v3',
        by: 'NVIDIA',
        licence: 'CC-BY-4.0',
        href: hf('nvidia/parakeet-tdt-0.6b-v3'),
        terms: 'credit',
        credit:
          'Speech recognition by Parakeet TDT, © NVIDIA Corporation, CC BY 4.0, converted to another file format.',
      },
      {
        name: 'pyannote speaker-diarization-community-1',
        by: 'pyannote.audio',
        licence: 'CC-BY-4.0',
        href: hf('pyannote/speaker-diarization-community-1'),
        terms: 'credit',
        credit:
          'Speakers found with speaker-diarization-community-1 by pyannote.audio (Hervé Bredin and others), with speaker embeddings by WeSpeaker, CC BY 4.0, converted to another file format.',
      },
      {
        name: 'Whisper',
        by: 'OpenAI',
        licence: 'MIT',
        href: hf('openai/whisper-large-v3-turbo'),
        terms: 'open',
      },
      {
        name: 'SAM Audio',
        by: 'Meta',
        licence: 'SAM License',
        href: 'https://github.com/facebookresearch/sam-audio/blob/main/LICENSE',
        terms: 'restricted',
        note: SAM_NOTE,
      },
    ],
  },
  {
    use: 'Photo and video library (OpenProcessor)',
    models: [
      {
        name: 'InsightFace face models',
        by: 'InsightFace',
        licence: 'Non-commercial research only',
        href: 'https://github.com/deepinsight/insightface#license',
        terms: 'restricted',
        note: "The project's code is MIT; the trained models are not.",
      },
      {
        name: 'SAM 3',
        by: 'Meta',
        licence: 'SAM License',
        href: 'https://github.com/facebookresearch/sam3/blob/main/LICENSE',
        terms: 'restricted',
        note: SAM_NOTE,
      },
      {
        name: 'Perception Encoder (PE-Core)',
        by: 'Meta',
        licence: 'Apache-2.0',
        href: hf('facebook/PE-Core-L14-336'),
        terms: 'open',
      },
      {
        name: 'MobileCLIP2',
        by: 'Apple',
        licence: 'Apple Machine Learning Research Model License',
        href: hf('apple/MobileCLIP2-S2'),
        terms: 'restricted',
        note: 'Research use only.',
      },
    ],
  },
];
