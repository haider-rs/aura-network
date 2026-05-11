export interface AuraContractIDL {
  address: string;
  metadata: {
    name: string;
    version: string;
    spec: string;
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
  accounts: Array<{
    name: string;
    discriminator: number[];
  }>;
  types: Array<{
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

export const AURA_IDL: AuraContractIDL = {
  address: "9GSQTgVhHXhYzQyQnom74gGY2v8TVxfc9wXWM6H1GRRs",
  metadata: {
    name: "aura_contract",
    version: "0.1.0",
    spec: "0.1.0"
  },
  instructions: [
    {
      name: "initialize_registry",
      discriminator: [181, 122, 39, 98, 240, 122, 199, 28],
      accounts: [
        {
          name: "registry",
          writable: true,
          pda: {
            seeds: [
              {
                kind: "const",
                value: [114, 101, 103, 105, 115, 116, 114, 121]
              }
            ]
          }
        },
        {
          name: "authority",
          writable: true,
          signer: true
        },
        {
          name: "system_program",
          address: "11111111111111111111111111111111"
        }
      ],
      args: []
    },
    {
      name: "create_task",
      discriminator: [120, 136, 206, 89, 139, 218, 135, 208],
      accounts: [
        {
          name: "registry",
          writable: true
        },
        {
          name: "task_account",
          writable: true,
          signer: true
        },
        {
          name: "creator",
          writable: true,
          signer: true
        },
        {
          name: "escrow_account",
          writable: true,
          pda: {
            seeds: [
              {
                kind: "const",
                value: [101, 115, 99, 114, 111, 119]
              }
            ]
          }
        },
        {
          name: "system_program",
          address: "11111111111111111111111111111111"
        }
      ],
      args: [
        {
          name: "trigger",
          type: {
            defined: "Trigger"
          }
        },
        {
          name: "task_type",
          type: {
            defined: "TaskType"
          }
        },
        {
          name: "recipient",
          type: "pubkey"
        },
        {
          name: "amount",
          type: "u64"
        }
      ]
    }
  ],
  accounts: [
    {
      name: "Registry",
      discriminator: [45, 175, 147, 63, 128, 186, 98, 90]
    },
    {
      name: "TaskAccount",
      discriminator: [54, 109, 177, 222, 188, 165, 219, 84]
    },
    {
      name: "NodeAccount",
      discriminator: [102, 65, 57, 242, 102, 78, 167, 214]
    }
  ],
  types: [
    {
      name: "Trigger",
      type: {
        kind: "enum",
        variants: [
          {
            name: "Slot",
            fields: [
              {
                name: "slot",
                type: "u64"
              }
            ]
          },
          {
            name: "AccountState",
            fields: [
              {
                name: "account",
                type: "pubkey"
              },
              {
                name: "condition_type",
                type: {
                  defined: "ConditionType"
                }
              },
              {
                name: "threshold",
                type: "u64"
              }
            ]
          }
        ]
      }
    },
    {
      name: "ConditionType",
      type: {
        kind: "enum",
        variants: [
          {
            name: "BalanceAbove"
          },
          {
            name: "BalanceBelow"
          }
        ]
      }
    },
    {
      name: "TaskType",
      type: {
        kind: "enum",
        variants: [
          {
            name: "Transfer"
          }
        ]
      }
    },
    {
      name: "TaskStatus",
      type: {
        kind: "enum",
        variants: [
          {
            name: "Pending"
          },
          {
            name: "Executed"
          },
          {
            name: "Failed"
          }
        ]
      }
    }
  ],
  events: [
    {
      name: "TaskCreated",
      discriminator: [246, 252, 116, 178, 215, 241, 237, 130]
    },
    {
      name: "TaskExecuted",
      discriminator: [17, 144, 175, 192, 151, 253, 12, 193]
    }
  ],
  errors: [
    {
      code: 6000,
      name: "InvalidTriggerSlot",
      msg: "Invalid trigger slot - must be in future"
    },
    {
      code: 6001,
      name: "TaskAlreadyExecuted",
      msg: "Task already executed"
    }
  ]
};
