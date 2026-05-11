export interface AuraContractIDL {
  address: string;
  metadata: {
    name: string;
    version: string;
    spec: string;
    description?: string;
  };
  instructions: Array<{
    name: string;
    discriminator: number[];
    accounts: Array<{
      name: string;
      writable?: boolean;
      signer?: boolean;
      pda?: {
        seeds: Array<{
          kind: string;
          value: number[];
        }>;
      };
      address?: string;
    }>;
    args: Array<{
      name: string;
      type: any;
    }>;
  }>;
  accounts?: Array<{
    name: string;
    discriminator: number[];
  }>;
  types?: Array<{
    name: string;
    type: any;
  }>;
  events?: Array<{
    name: string;
    discriminator: number[];
  }>;
  errors?: Array<{
    code: number;
    name: string;
    msg: string;
  }>;
}
