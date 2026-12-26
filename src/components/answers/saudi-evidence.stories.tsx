import type { EvidenceCard, LibraryPassage } from '@contracts/index';
import type { Meta, StoryObj } from '@storybook/react-vite';
import { DefaultChip } from './default-chip';
import { FactsSheet } from './facts-sheet';
import { LibraryPassageCard } from './library-passage-card';
import { RegisterCheckCard } from './register-check-card';

const fact={id:'P1',kind:'public_observation',label:'CPI inflation',summary:'1.82% y/y',values:{period:'2026-08',display:'1.82',unitLabel:'% y/y',sourceLine:'GASTAT via DataSaudi'},seriesKey:{entityId:'SAU',entityName:'Saudi Arabia',metric:'inflation_cpi',period:'2026-08',periodOrdinal:202608,unit:'% y/y'},citation:null,sourceKind:'public_dataset',asOf:'2026-08-01T00:00:00Z',confidence:1,usedBy:[]} as EvidenceCard;
const passage=(language:'en'|'ar'):LibraryPassage=>({id:71,documentId:'companies-law',title:'Companies Law',text:language==='ar'?'يجب على عضو مجلس الإدارة الإفصاح عن أي مصلحة مباشرة أو غير مباشرة.':'A director shall disclose any direct or indirect interest in the transaction.',page:34,bbox:null,anchor:language==='ar'?'المادة الحادية والسبعون':'Article 71',docType:'law',issuer:'Bureau of Experts',language,versionDate:'2022-06-30',snapshotSha256:'abc'});
const meta:Meta={title:'Saudi data/Evidence components'}; export default meta; type Story=StoryObj;
export const Facts:Story={render:()=><FactsSheet cards={[fact]} />};
export const Defaults:Story={render:()=><DefaultChip label="All items" options={['All items','Food','Housing','Transport','Other']} />};
export const RegisterFound:Story={render:()=><RegisterCheckCard state="found" name="Example CPAs" register="CMA accounting firms" retrieved="5 Oct 2026" detail="The normalized name matched the retrieved register." />};
export const RegisterNotFound:Story={render:()=><RegisterCheckCard state="not_found" name="Example Audit" register="CMA accounting firms" retrieved="5 Oct 2026" detail="Review the spelling and the cited snapshot." />};
export const RegisterStale:Story={render:()=><RegisterCheckCard state="blind_spot" name="Example Audit" register="CMA accounting firms" retrieved="never" detail="Refresh or import the register before review." />};
export const EnglishArticle:Story={render:()=><LibraryPassageCard passage={passage('en')} />};
export const ArabicArticle:Story={render:()=><LibraryPassageCard passage={passage('ar')} />};
