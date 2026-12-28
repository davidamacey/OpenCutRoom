/** Lucide icons (ISC), one deep import each so the bundle holds only these. */
import type { LucideIcon } from '@lucide/svelte';
import Activity from '@lucide/svelte/icons/activity';
import ArrowLeft from '@lucide/svelte/icons/arrow-left';
import AudioLines from '@lucide/svelte/icons/audio-lines';
import AudioWaveform from '@lucide/svelte/icons/audio-waveform';
import Bot from '@lucide/svelte/icons/bot';
import Check from '@lucide/svelte/icons/check';
import ChevronDown from '@lucide/svelte/icons/chevron-down';
import ChevronLeft from '@lucide/svelte/icons/chevron-left';
import ChevronRight from '@lucide/svelte/icons/chevron-right';
import CircleCheck from '@lucide/svelte/icons/circle-check';
import ClipboardCheck from '@lucide/svelte/icons/clipboard-check';
import CloudCheck from '@lucide/svelte/icons/cloud-check';
import Combine from '@lucide/svelte/icons/combine';
import Copy from '@lucide/svelte/icons/copy';
import Cpu from '@lucide/svelte/icons/cpu';
import Crosshair from '@lucide/svelte/icons/crosshair';
import Diamond from '@lucide/svelte/icons/diamond';
import Download from '@lucide/svelte/icons/download';
import EarOff from '@lucide/svelte/icons/ear-off';
import ExternalLink from '@lucide/svelte/icons/external-link';
import Fingerprint from '@lucide/svelte/icons/fingerprint-pattern';
import FolderOpen from '@lucide/svelte/icons/folder-open';
import Gauge from '@lucide/svelte/icons/gauge';
import GripVertical from '@lucide/svelte/icons/grip-vertical';
import Info from '@lucide/svelte/icons/info';
import Keyboard from '@lucide/svelte/icons/keyboard';
import Spline from '@lucide/svelte/icons/spline';
import Languages from '@lucide/svelte/icons/languages';
import Layers from '@lucide/svelte/icons/layers';
import Library from '@lucide/svelte/icons/library';
import Link2 from '@lucide/svelte/icons/link-2';
import ListChecks from '@lucide/svelte/icons/list-checks';
import LoaderCircle from '@lucide/svelte/icons/loader-circle';
import LogOut from '@lucide/svelte/icons/log-out';
import MessageSquareText from '@lucide/svelte/icons/message-square-text';
import Mic from '@lucide/svelte/icons/mic';
import Pause from '@lucide/svelte/icons/pause';
import Pencil from '@lucide/svelte/icons/pencil';
import Play from '@lucide/svelte/icons/play';
import Plus from '@lucide/svelte/icons/plus';
import RefreshCw from '@lucide/svelte/icons/refresh-cw';
import Repeat from '@lucide/svelte/icons/repeat';
import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
import Scissors from '@lucide/svelte/icons/scissors';
import Search from '@lucide/svelte/icons/search';
import Settings from '@lucide/svelte/icons/settings';
import SkipBack from '@lucide/svelte/icons/skip-back';
import SkipForward from '@lucide/svelte/icons/skip-forward';
import SlidersHorizontal from '@lucide/svelte/icons/sliders-horizontal';
import Split from '@lucide/svelte/icons/split';
import Square from '@lucide/svelte/icons/square';
import SquareDashed from '@lucide/svelte/icons/square-dashed';
import Tag from '@lucide/svelte/icons/tag';
import Tags from '@lucide/svelte/icons/tags';
import Trash2 from '@lucide/svelte/icons/trash-2';
import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
import Undo2 from '@lucide/svelte/icons/undo-2';
import Upload from '@lucide/svelte/icons/upload';
import UserPlus from '@lucide/svelte/icons/user-plus';
import Users from '@lucide/svelte/icons/users';
import Volume2 from '@lucide/svelte/icons/volume-2';
import VolumeX from '@lucide/svelte/icons/volume-x';
import WandSparkles from '@lucide/svelte/icons/wand-sparkles';
import X from '@lucide/svelte/icons/x';
import ZoomIn from '@lucide/svelte/icons/zoom-in';
import ZoomOut from '@lucide/svelte/icons/zoom-out';

export const ICONS = {
  activity: Activity,
  'arrow-left': ArrowLeft,
  'audio-lines': AudioLines,
  'audio-waveform': AudioWaveform,
  bot: Bot,
  check: Check,
  'chevron-down': ChevronDown,
  'chevron-left': ChevronLeft,
  'chevron-right': ChevronRight,
  'circle-check': CircleCheck,
  'clipboard-check': ClipboardCheck,
  'cloud-check': CloudCheck,
  combine: Combine,
  copy: Copy,
  cpu: Cpu,
  crosshair: Crosshair,
  diamond: Diamond,
  download: Download,
  'ear-off': EarOff,
  'external-link': ExternalLink,
  'fingerprint-pattern': Fingerprint,
  'folder-open': FolderOpen,
  gauge: Gauge,
  'grip-vertical': GripVertical,
  info: Info,
  keyboard: Keyboard,
  spline: Spline,
  languages: Languages,
  layers: Layers,
  library: Library,
  'link-2': Link2,
  'list-checks': ListChecks,
  'loader-circle': LoaderCircle,
  'log-out': LogOut,
  'message-square-text': MessageSquareText,
  mic: Mic,
  pause: Pause,
  pencil: Pencil,
  play: Play,
  plus: Plus,
  'refresh-cw': RefreshCw,
  repeat: Repeat,
  'rotate-ccw': RotateCcw,
  scissors: Scissors,
  search: Search,
  settings: Settings,
  'skip-back': SkipBack,
  'skip-forward': SkipForward,
  'sliders-horizontal': SlidersHorizontal,
  split: Split,
  square: Square,
  'square-dashed': SquareDashed,
  tag: Tag,
  tags: Tags,
  'trash-2': Trash2,
  'triangle-alert': TriangleAlert,
  'undo-2': Undo2,
  upload: Upload,
  'user-plus': UserPlus,
  users: Users,
  'volume-2': Volume2,
  'volume-x': VolumeX,
  'wand-sparkles': WandSparkles,
  x: X,
  'zoom-in': ZoomIn,
  'zoom-out': ZoomOut,
} satisfies Record<string, LucideIcon>;

export type IconName = keyof typeof ICONS;
