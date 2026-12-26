import type { PackStatus } from '@contracts/index';
import type { Meta, StoryObj } from '@storybook/react-vite';
import { DataLibraryRow } from './data-library-row';

const base:PackStatus={id:'nsdp_sdmx',titleEn:'Saudi statistics (NSDP)',titleAr:'الإحصاءات السعودية',tier:'A',status:'ready',lastAttemptAt:1791158400,lastSuccessAt:1791158400,publisherAsOf:'2026-08',message:null,seriesCount:316,observationCount:18420};
const meta={title:'Saudi data/Data Library row',component:DataLibraryRow,args:{pack:base,onRefresh:()=>undefined,onImport:()=>undefined}} satisfies Meta<typeof DataLibraryRow>;
export default meta; type Story=StoryObj<typeof meta>;
export const Ready:Story={};
export const Syncing:Story={args:{pack:{...base,status:'syncing'},busy:true}};
export const Stale:Story={args:{pack:{...base,status:'stale',publisherAsOf:'2019'}}};
export const Unreachable:Story={args:{pack:{...base,status:'unreachable',message:"Didn't respond from this network."}}};
export const Blocked:Story={args:{pack:{...base,status:'blocked'}}};
export const Drifted:Story={args:{pack:{...base,status:'drifted'}}};
export const Imported:Story={args:{pack:{...base,message:'Imported government file',lastSuccessAt:1791158400}}};
