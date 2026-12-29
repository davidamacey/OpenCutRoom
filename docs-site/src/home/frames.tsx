import type {ReactNode} from 'react';

/** The frames of the hero picture: flat drawings, one for each line of the recording. */

const ink = '#2b2320';
const wood = '#c98d4b';
const woodDark = '#9c6530';
const skin = '#e6b08a';

function Room({children}: {children: ReactNode}) {
  return (
    <>
      <rect width="160" height="112" fill="#5f9a94" />
      <rect x="112" y="14" width="34" height="26" fill="#d6ebe2" />
      <path d="M129 14v26M112 27h34" stroke="#467a75" strokeWidth="2" />
      <path d="M8 30h36" stroke="#3f6f6a" strokeWidth="3" />
      <path d="M14 30v-9h6v9M26 30V17h5v13M35 30v-6h6v6" fill="#e2c46c" />
      {children}
      <rect y="92" width="160" height="20" fill={wood} />
      <path d="M0 92h160" stroke={woodDark} strokeWidth="2" />
    </>
  );
}

function Maker({mouth, look = 0, x = 78, children}: {mouth: string; look?: number; x?: number; children?: ReactNode}) {
  return (
    <g transform={`translate(${x} 0)`}>
      <path d="M-27 96c0-25 9-34 27-34s27 9 27 34z" fill="#e9dcc0" />
      <path d="M-13 65l3 31h20l3-31-6-3H-7z" fill="#3c5a78" />
      <rect x="-6" y="52" width="12" height="13" fill="#d39c76" />
      <circle cy="40" r="17" fill={skin} />
      <path d="M-18 39c-3-22 14-26 23-21 9-1 15 9 13 21-5-3-7-8-8-12-8 4-18 4-22 2-1 4-3 8-6 10z" fill={ink} />
      <circle cx={-6 + look} cy="40" r="1.9" fill={ink} />
      <circle cx={7 + look} cy="40" r="1.9" fill={ink} />
      <path d={mouth} fill="none" stroke={ink} strokeWidth="2" strokeLinecap="round" />
      {children}
    </g>
  );
}

function BirdBox() {
  return (
    <>
      <path d="M-20-12L0-32l20 20v36h-40z" fill="#e0ac6a" />
      <path d="M-26-8L0-35l26 27" fill="none" stroke={woodDark} strokeWidth="6" strokeLinejoin="round" />
      <circle r="7.5" cy="-4" fill={ink} />
      <path d="M0 9v6" stroke={woodDark} strokeWidth="4" strokeLinecap="round" />
    </>
  );
}

const drawings: Record<string, ReactNode> = {
  hello: (
    <Room>
      <Maker x={60} look={3} mouth="M-4 48q4-3 8 1">
        <path d="M22 78c14-2 15-14 9-22" fill="none" stroke="#e9dcc0" strokeWidth="10" strokeLinecap="round" />
        <circle cx="30" cy="54" r="6" fill={skin} />
      </Maker>
    </Room>
  ),
  today: (
    <Room>
      <Maker x={56} mouth="M-6 46q6 7 12 0" />
      <g transform="rotate(5 116 70)">
        <rect x="92" y="46" width="46" height="46" fill="#fbf7ea" />
        <path d="M103 84V66l12-11 12 11v18z" fill="none" stroke="#3c5a78" strokeWidth="2.5" />
        <circle cx="115" cy="71" r="4" fill="none" stroke="#3c5a78" strokeWidth="2" />
      </g>
      <circle cx="92" cy="74" r="6" fill={skin} />
    </Room>
  ),
  sorry: (
    <Room>
      <Maker mouth="M-5 50q5-4 10 0">
        <path d="M26 84C36 70 26 52 12 42" fill="none" stroke="#e9dcc0" strokeWidth="11" strokeLinecap="round" />
        <path d="M14 48L-9 35M14 43L-7 30M13 38L-3 26" stroke={skin} strokeWidth="6" strokeLinecap="round" />
        <path d="M12 47L-9 36M12 42L-6 31" stroke="#c98f69" strokeWidth="1.2" />
      </Maker>
    </Room>
  ),
  plank: (
    <Room>
      <Maker mouth="M-6 46q6 7 12 0" />
      <rect x="8" y="70" width="144" height="17" rx="1" fill="#e0ac6a" />
      <path d="M16 76h48M74 81h66M22 82h20M92 75h30" stroke={woodDark} strokeWidth="1.5" />
      <circle cx="46" cy="72" r="6" fill={skin} />
      <circle cx="112" cy="72" r="6" fill={skin} />
    </Room>
  ),
  dog: (
    <Room>
      <Maker x={42} look={5} mouth="M1 47a4 4 0 1 0 8 0a4 4 0 1 0-8 0" />
      <g transform="translate(106 66)">
        <path d="M-24 40c-2-26 6-40 24-40s28 14 26 40z" fill="#8a5a34" />
        <path d="M-19-10c-13 0-14 20-9 30 8-2 11-14 13-24zM19-10c13 0 14 20 9 30-8-2-11-14-13-24z" fill="#5f3b20" />
        <ellipse rx="21" ry="20" fill="#a8703f" />
        <ellipse cy="9" rx="12" ry="9" fill="#f0dcc0" />
        <ellipse cy="4" rx="5" ry="3.6" fill={ink} />
        <circle cx="-8" cy="-5" r="2.6" fill={ink} />
        <circle cx="8" cy="-5" r="2.6" fill={ink} />
        <path d="M-3 14h7v7a3.5 3.5 0 0 1-7 0z" fill="#e4788a" />
      </g>
    </Room>
  ),
  pieces: (
    <>
      <rect width="160" height="112" fill={wood} />
      <path d="M0 24h160M0 60h160M0 94h160" stroke="#b67c3c" strokeWidth="2" />
      <g fill="#edc188" stroke={woodDark} strokeWidth="1.5">
        <path d="M14 16h30v30H14zM52 16h30v30H52zM14 56h30v38H14zM52 94V70l15-14 15 14v24zM90 94V70l15-14 15 14v24zM90 16h22v30H90z" />
      </g>
      <circle cx="105" cy="78" r="5.5" fill={ink} />
      <path d="M128 100l14-62 9 2-9 62z" fill="#dfe5e6" />
      <path d="M138 40l4-22c1-6 13-4 12 3l-4 22z" fill="#c8371f" />
    </>
  ),
  pencil: (
    <Room>
      <Maker look={-3} mouth="M-5 49h9">
        <path d="M12 34l19-9" stroke="#e9b730" strokeWidth="4.5" />
        <path d="M31 25l5-2.500" stroke={ink} strokeWidth="3" />
        <path d="M-9 33l7 2M4 34l7-3" stroke={ink} strokeWidth="1.8" strokeLinecap="round" />
        <path d="M-26 82c-12 2-20 4-26 10" fill="none" stroke="#e9dcc0" strokeWidth="10" strokeLinecap="round" />
      </Maker>
      <path d="M116 92l6-14 14 4 4 10z" fill="#fbf7ea" />
    </Room>
  ),
  screws: (
    <>
      <rect width="160" height="112" fill="#5f9a94" />
      <rect y="92" width="160" height="20" fill={wood} />
      <g transform="translate(64 64) scale(1.2)">
        <BirdBox />
      </g>
      <path d="M92 66h18" stroke="#dfe5e6" strokeWidth="4" />
      <rect x="110" y="59" width="32" height="14" rx="6" fill="#c8371f" />
      <path d="M124 92c-6-12-4-22 4-32l18-2 14 6v28z" fill={skin} />
      <path d="M142 56h18v38h-20z" fill="#e9dcc0" />
    </>
  ),
  tenant: (
    <>
      <rect width="160" height="112" fill="#bfe0e2" />
      <circle cx="24" cy="22" r="11" fill="#f4d774" />
      <path d="M96 0h30v112H92z" fill="#7c5533" />
      <path d="M126 8c18-14 40-2 34 14 8 14-12 26-26 14zM98 6C78-8 52-2 58 12c-10 14 16 22 32 8z" fill="#5c8f4a" />
      <g transform="translate(106 66)">
        <BirdBox />
      </g>
      <g transform="translate(62 66)">
        <path d="M-14 4l-14-5 13-4z" fill="#33507a" />
        <ellipse rx="15" ry="11" fill="#4b77ad" />
        <circle cx="12" cy="-9" r="8.500" fill="#4b77ad" />
        <path d="M6 7c8 0 9-7 8-12-6 1-12 6-14 12z" fill="#f0c9a0" />
        <path d="M19-10l8 2-7 3z" fill="#e9b730" />
        <circle cx="14" cy="-11" r="1.700" fill={ink} />
        <path d="M-3 11v7M4 11v7" stroke={ink} strokeWidth="1.800" />
      </g>
      <path d="M44 84h44" stroke="#7c5533" strokeWidth="5" strokeLinecap="round" />
    </>
  ),
};

export default function Frame({id}: {id: string}): ReactNode {
  return (
    <svg viewBox="0 0 160 112" aria-hidden="true" focusable="false">
      {drawings[id]}
    </svg>
  );
}
